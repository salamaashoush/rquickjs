use core::sync::atomic::AtomicI32;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use crate::{
    atom::PredefinedAtom,
    class::{ClassKind, JsClass, Readable, Trace, Tracer, Writable},
    function::This,
    object::Accessor,
    test_with,
    value::Constructor,
    CatchResultExt, Class, Context, Ctx, FromIteratorJs, FromJs, Function, IntoJs, JsLifetime,
    Object, Result, Runtime, Value,
};

/// Test circular references.
#[test]
fn trace() {
    pub struct Container<'js> {
        inner: Vec<Class<'js, Container<'js>>>,
        test: Arc<AtomicBool>,
    }

    impl<'js> Drop for Container<'js> {
        fn drop(&mut self) {
            self.test.store(true, Ordering::SeqCst);
        }
    }

    impl<'js> Trace<'js> for Container<'js> {
        fn trace<'a>(&self, tracer: Tracer<'a, 'js>) {
            self.inner.iter().for_each(|x| x.trace(tracer))
        }
    }

    unsafe impl<'js> JsLifetime<'js> for Container<'js> {
        type Changed<'to> = Container<'to>;
    }

    impl<'js> JsClass<'js> for Container<'js> {
        const NAME: &'static str = "Container";

        type Mutable = Writable;

        fn prototype(ctx: &crate::Ctx<'js>) -> crate::Result<Option<crate::Object<'js>>> {
            Ok(Some(Object::new(ctx.clone())?))
        }

        fn constructor(
            _ctx: &crate::Ctx<'js>,
        ) -> crate::Result<Option<crate::value::Constructor<'js>>> {
            Ok(None)
        }
    }

    let rt = Runtime::new().unwrap();
    let ctx = Context::full(&rt).unwrap();

    let drop_test = Arc::new(AtomicBool::new(false));

    ctx.with(|ctx| {
        let cls = Class::instance(
            ctx.clone(),
            Container {
                inner: Vec::new(),
                test: drop_test.clone(),
            },
        )
        .unwrap();

        assert!(cls.instance_of::<Container>());

        let cls_clone = cls.clone();
        cls.borrow_mut().inner.push(cls_clone);
    });
    rt.run_gc();
    assert!(drop_test.load(Ordering::SeqCst));
    ctx.with(|ctx| {
        let cls = Class::instance(
            ctx.clone(),
            Container {
                inner: Vec::new(),
                test: drop_test.clone(),
            },
        )
        .unwrap();
        let cls_clone = cls.clone();
        cls.borrow_mut().inner.push(cls_clone);
        ctx.globals().set("t", cls).unwrap();
    });
}

#[derive(Clone, Copy)]
pub struct Vec3 {
    x: f32,
    y: f32,
    z: f32,
}

impl Vec3 {
    pub fn new(x: f32, y: f32, z: f32) -> Self {
        Vec3 { x, y, z }
    }

    pub fn add(self, v: Vec3) -> Self {
        Vec3 {
            x: self.x + v.x,
            y: self.y + v.y,
            z: self.z + v.z,
        }
    }
}

impl<'js> Trace<'js> for Vec3 {
    fn trace<'a>(&self, _tracer: Tracer<'a, 'js>) {}
}

impl<'js> FromJs<'js> for Vec3 {
    fn from_js(ctx: &crate::Ctx<'js>, value: crate::Value<'js>) -> crate::Result<Self> {
        Ok(*Class::<Vec3>::from_js(ctx, value)?.try_borrow()?)
    }
}

impl<'js> IntoJs<'js> for Vec3 {
    fn into_js(self, ctx: &crate::Ctx<'js>) -> crate::Result<crate::Value<'js>> {
        Class::instance(ctx.clone(), self).into_js(ctx)
    }
}

unsafe impl<'js> JsLifetime<'js> for Vec3 {
    type Changed<'to> = Vec3;
}

impl<'js> JsClass<'js> for Vec3 {
    const NAME: &'static str = "Vec3";

    type Mutable = Writable;

    fn prototype(ctx: &crate::Ctx<'js>) -> crate::Result<Option<crate::Object<'js>>> {
        let proto = Object::new(ctx.clone())?;
        let func = Function::new(ctx.clone(), |this: This<Vec3>, other: Vec3| this.add(other))?
            .with_name("add")?;

        proto.set("add", func)?;
        Ok(Some(proto))
    }

    fn constructor(ctx: &crate::Ctx<'js>) -> crate::Result<Option<crate::value::Constructor<'js>>> {
        let constr =
            Constructor::new_class::<Vec3, _, _>(ctx.clone(), |x: f32, y: f32, z: f32| {
                Vec3::new(x, y, z)
            })?;

        Ok(Some(constr))
    }
}

#[test]
fn constructor() {
    test_with(|ctx| {
        Class::<Vec3>::define(&ctx.globals()).unwrap();

        let v = ctx
            .eval::<Vec3, _>(
                r"
                let a = new Vec3(1,2,3);
                let b = new Vec3(4,2,8);
                a.add(b)
            ",
            )
            .catch(&ctx)
            .unwrap();

        approx::assert_abs_diff_eq!(v.x, 5.0);
        approx::assert_abs_diff_eq!(v.y, 4.0);
        approx::assert_abs_diff_eq!(v.z, 11.0);

        let name: String = ctx.eval("new Vec3(1,2,3).constructor.name").unwrap();
        assert_eq!(name, Vec3::NAME);
    })
}

#[test]
fn extend_class() {
    test_with(|ctx| {
        Class::<Vec3>::define(&ctx.globals()).unwrap();

        let v = ctx
            .eval::<Vec3, _>(
                r"
                    class Vec4 extends Vec3 {
                        w = 0;
                        constructor(x,y,z,w){
                            super(x,y,z);
                            this.w
                        }
                    }

                    new Vec4(1,2,3,4);
                ",
            )
            .catch(&ctx)
            .unwrap();

        approx::assert_abs_diff_eq!(v.x, 1.0);
        approx::assert_abs_diff_eq!(v.y, 2.0);
        approx::assert_abs_diff_eq!(v.z, 3.0);
    })
}

#[test]
fn get_prototype() {
    pub struct X;

    impl<'js> Trace<'js> for X {
        fn trace<'a>(&self, _tracer: Tracer<'a, 'js>) {}
    }

    unsafe impl<'js> JsLifetime<'js> for X {
        type Changed<'to> = X;
    }

    impl<'js> JsClass<'js> for X {
        const NAME: &'static str = "X";

        type Mutable = Readable;

        fn prototype(ctx: &crate::Ctx<'js>) -> crate::Result<Option<Object<'js>>> {
            let object = Object::new(ctx.clone())?;
            object.set("foo", "bar")?;
            Ok(Some(object))
        }

        fn constructor(_ctx: &crate::Ctx<'js>) -> crate::Result<Option<Constructor<'js>>> {
            Ok(None)
        }
    }

    test_with(|ctx| {
        let proto = Class::<X>::prototype(&ctx).unwrap().unwrap();
        assert_eq!(proto.get::<_, String>("foo").unwrap(), "bar")
    })
}

#[test]
fn instance_of_non_class_object_does_not_leave_pending_exception() {
    test_with(|ctx| {
        // A plain object isn't backed by any Rust class, so the underlying
        // class-id check inside `instance_of` genuinely fails here (as
        // opposed to checking one Rust class against another, where the
        // class ids match and only a later, exception-free v-table
        // comparison tells the classes apart).
        let plain = Object::new(ctx.clone()).unwrap();

        assert!(!plain.instance_of::<Vec3>());

        // A negative `instance_of` result is an ordinary outcome, not an
        // error: it must not leave a pending exception on the runtime for
        // unrelated code to trip over later.
        assert!(!ctx.has_exception());

        // The context must still be perfectly usable afterwards.
        let sum: i32 = ctx.eval("1 + 1").unwrap();
        assert_eq!(sum, 2);
    })
}

#[test]
fn generic_types() {
    pub struct DebugPrinter<D: std::fmt::Debug> {
        d: D,
    }

    impl<'js, D: std::fmt::Debug> Trace<'js> for DebugPrinter<D> {
        fn trace<'a>(&self, _tracer: Tracer<'a, 'js>) {}
    }

    unsafe impl<'js, D: std::fmt::Debug + 'static> JsLifetime<'js> for DebugPrinter<D> {
        type Changed<'to> = DebugPrinter<D>;
    }

    impl<'js, D: std::fmt::Debug + 'static> JsClass<'js> for DebugPrinter<D> {
        const NAME: &'static str = "DebugPrinter";

        type Mutable = Readable;

        fn prototype(ctx: &crate::Ctx<'js>) -> crate::Result<Option<Object<'js>>> {
            let object = Object::new(ctx.clone())?;
            object.set(
                "to_debug_string",
                Function::new(
                    ctx.clone(),
                    |this: This<Class<DebugPrinter<D>>>| -> crate::Result<String> {
                        Ok(format!("{:?}", this.0.borrow().d))
                    },
                ),
            )?;
            Ok(Some(object))
        }

        fn constructor(_ctx: &crate::Ctx<'js>) -> crate::Result<Option<Constructor<'js>>> {
            Ok(None)
        }
    }

    test_with(|ctx| {
        let a = Class::instance(ctx.clone(), DebugPrinter { d: 42usize });
        let b = Class::instance(
            ctx.clone(),
            DebugPrinter {
                d: "foo".to_string(),
            },
        );

        ctx.globals().set("a", a).unwrap();
        ctx.globals().set("b", b).unwrap();

        assert_eq!(
            ctx.eval::<String, _>(r#" a.to_debug_string() "#)
                .catch(&ctx)
                .unwrap(),
            "42"
        );
        assert_eq!(
            ctx.eval::<String, _>(r#" b.to_debug_string() "#)
                .catch(&ctx)
                .unwrap(),
            "\"foo\""
        );

        if ctx
            .globals()
            .get::<_, Class<DebugPrinter<String>>>("a")
            .is_ok()
        {
            panic!("Conversion should fail")
        }
        if ctx
            .globals()
            .get::<_, Class<DebugPrinter<usize>>>("b")
            .is_ok()
        {
            panic!("Conversion should fail")
        }

        ctx.globals()
            .get::<_, Class<DebugPrinter<usize>>>("a")
            .unwrap();
        ctx.globals()
            .get::<_, Class<DebugPrinter<String>>>("b")
            .unwrap();
    })
}

#[test]
fn exotic() {
    pub struct ExoticIterator {
        curr_state: Arc<AtomicI32>,
    }

    impl<'js> Trace<'js> for ExoticIterator {
        fn trace<'a>(&self, _tracer: Tracer<'a, 'js>) {}
    }

    unsafe impl<'js> JsLifetime<'js> for ExoticIterator {
        type Changed<'to> = ExoticIterator;
    }

    impl<'js> JsClass<'js> for ExoticIterator {
        const NAME: &'static str = "ExoticIterator";

        type Mutable = Readable;

        const KIND: ClassKind = ClassKind::Exotic;

        fn prototype(ctx: &crate::Ctx<'js>) -> crate::Result<Option<crate::Object<'js>>> {
            Ok(Some(crate::Object::new(ctx.clone())?))
        }

        fn constructor(
            _ctx: &crate::Ctx<'js>,
        ) -> crate::Result<Option<crate::value::Constructor<'js>>> {
            Ok(None)
        }

        fn exotic_get_property(
            this: &crate::class::JsCell<'js, Self>,
            ctx: &crate::Ctx<'js>,
            atom: crate::Atom<'js>,
            _receiver: crate::Value<'js>,
        ) -> crate::Result<crate::Value<'js>> {
            println!("Get property [iter]: {}", atom.to_string()?);
            if atom.to_string()? == "next" {
                let state = this.borrow().curr_state.clone();
                Ok(Function::new(ctx.clone(), move |ctx: crate::Ctx<'js>| {
                    // A really awful iterator thats implemented as a handwritten state machine
                    //
                    // Do not use this in production
                    if state.load(Ordering::SeqCst) <= 1 {
                        state.store(2, Ordering::SeqCst);

                        let val = crate::Object::from_iter_js(
                            &ctx,
                            [
                                ("done", false.into_js(&ctx)?),
                                ("value", vec!["hello", "1292"].into_js(&ctx)?),
                            ],
                        )?
                        .into_value();

                        Ok::<crate::Value<'_>, crate::Error>(val)
                    } else if state.load(Ordering::SeqCst) == 2 {
                        state.fetch_add(1, Ordering::SeqCst);

                        let val = crate::Object::from_iter_js(
                            &ctx,
                            [
                                ("done", false.into_js(&ctx)?),
                                (
                                    "value",
                                    vec!["i".into_js(&ctx)?, 43.into_js(&ctx)?].into_js(&ctx)?,
                                ),
                            ],
                        )?
                        .into_value();

                        Ok(val)
                    } else {
                        state.fetch_add(1, Ordering::SeqCst);

                        let val = crate::Object::from_iter_js(
                            &ctx,
                            [
                                ("done", true.into_js(&ctx)?),
                                ("value", crate::Value::new_undefined(ctx.clone())),
                            ],
                        )?
                        .into_value();

                        Ok(val)
                    }
                })?
                .into_value())
            } else {
                Ok(crate::Value::new_undefined(ctx.clone()))
            }
        }

        fn exotic_has_property(
            this: &super::JsCell<'js, Self>,
            _ctx: &crate::Ctx<'js>,
            atom: crate::Atom<'js>,
        ) -> crate::Result<bool> {
            let _ = this;
            Ok(atom.to_string()? == "next")
        }
    }

    #[derive(Clone)]
    pub struct Exotic {
        pub i: i32,
    }

    impl<'js> Trace<'js> for Exotic {
        fn trace<'a>(&self, _tracer: Tracer<'a, 'js>) {}
    }

    unsafe impl<'js> JsLifetime<'js> for Exotic {
        type Changed<'to> = Exotic;
    }

    impl<'js> JsClass<'js> for Exotic {
        const NAME: &'static str = "Exotic";

        type Mutable = Writable;

        const KIND: ClassKind = ClassKind::Exotic;

        fn prototype(ctx: &crate::Ctx<'js>) -> crate::Result<Option<crate::Object<'js>>> {
            Ok(Some(crate::Object::new(ctx.clone())?))
        }

        fn constructor(
            _ctx: &crate::Ctx<'js>,
        ) -> crate::Result<Option<crate::value::Constructor<'js>>> {
            Ok(None)
        }

        fn exotic_get_property(
            this: &crate::class::JsCell<'js, Self>,
            ctx: &crate::Ctx<'js>,
            atom: crate::Atom<'js>,
            _receiver: crate::Value<'js>,
        ) -> crate::Result<crate::Value<'js>> {
            let symbol_iterator = crate::Atom::from_predefined(
                ctx.clone(),
                crate::atom::PredefinedAtom::SymbolIterator,
            );
            println!("Get property: {}", atom.to_string()?);
            if atom.to_string()? == "hello" {
                assert!(this.borrow().i == 42);
                Ok("world".into_js(ctx)?)
            } else if atom.to_string()? == "toString" {
                Ok(Function::new(ctx.clone(), || {
                    let f = "class Exotic { [native code] }";
                    Ok::<&'static str, crate::Error>(f)
                })?
                .into_value())
            } else if atom == symbol_iterator {
                println!("Getting iterator");
                let exotic = Class::<ExoticIterator>::instance(
                    ctx.clone(),
                    ExoticIterator {
                        curr_state: Arc::default(),
                    },
                )?;
                println!("Returning ExoticIterator");
                Ok(Function::new(ctx.clone(), move || {
                    Ok::<crate::Value<'_>, crate::Error>(exotic.clone().into_value())
                })?
                .into_value())
            } else {
                Ok(crate::Value::new_null(ctx.clone()))
            }
        }

        fn exotic_set_property(
            this: &super::JsCell<'js, Self>,
            ctx: &crate::Ctx<'js>,
            atom: crate::Atom<'js>,
            _receiver: crate::Value<'js>,
            _value: crate::Value<'js>,
        ) -> crate::Result<bool> {
            let _ = this;
            if atom.to_string()? == "i" {
                let Some(new_i) = _value.as_int() else {
                    let err_val =
                        crate::String::from_str(ctx.clone(), "i must be an integer")?.into_value();
                    return Err(ctx.throw(err_val));
                };
                this.borrow_mut().i = new_i;
                return Ok(true);
            }
            let err_val =
                crate::String::from_str(ctx.clone(), "Properties are read-only")?.into_value();
            Err(ctx.throw(err_val))
        }

        fn exotic_has_property(
            this: &super::JsCell<'js, Self>,
            _ctx: &crate::Ctx<'js>,
            atom: crate::Atom<'js>,
        ) -> crate::Result<bool> {
            let _ = this;
            println!("Got atom: {}", atom.to_string()?);
            Ok(atom.to_string()? == "hello"
                || atom.to_string()? == "i"
                || atom.to_string()? == "toString")
        }

        fn exotic_delete_property(
            _this: &super::JsCell<'js, Self>,
            ctx: &crate::Ctx<'js>,
            _atom: crate::Atom<'js>,
        ) -> crate::Result<bool> {
            let err_val =
                crate::String::from_str(ctx.clone(), "Properties cannot be deleted")?.into_value();
            Err(ctx.throw(err_val))
        }

        fn exotic_get_own_property(
            this: &super::JsCell<'js, Self>,
            ctx: &crate::Ctx<'js>,
            atom: crate::Atom<'js>,
        ) -> crate::Result<Option<super::PropertyDescriptor<'js>>> {
            let name = atom.to_string()?;
            if name == "hello" || name == "i" {
                let value = if name == "hello" {
                    "world".into_js(ctx)?
                } else {
                    this.borrow().i.into_js(ctx)?
                };
                Ok(Some(super::PropertyDescriptor::new_value(
                    value, true, true, false,
                )))
            } else {
                Ok(None)
            }
        }

        fn exotic_get_own_property_names(
            _this: &super::JsCell<'js, Self>,
            ctx: &crate::Ctx<'js>,
        ) -> crate::Result<Vec<super::PropertyName<'js>>> {
            Ok(vec![
                super::PropertyName {
                    atom: crate::Atom::from_str(ctx.clone(), "hello")?,
                    is_enumerable: true,
                },
                super::PropertyName {
                    atom: crate::Atom::from_str(ctx.clone(), "i")?,
                    is_enumerable: true,
                },
            ])
        }
    }

    test_with(|ctx| {
        let exotic = Class::<Exotic>::instance(ctx.clone(), Exotic { i: 0 }).unwrap();
        ctx.globals().set("exotic", exotic).unwrap();
        ctx.globals()
            .set(
                "assert",
                Function::new(
                    ctx.clone(),
                    |ctx: crate::Ctx<'_>, cond: bool, msg: String| {
                        if !cond {
                            let err_val = crate::String::from_str(ctx.clone(), &msg)?.into_value();
                            return Err(ctx.throw(err_val));
                        }
                        Ok(())
                    },
                ),
            )
            .unwrap();

        let v = ctx
                .eval::<String, _>(
                    r"
                if(exotic.foo !== null) {
                    throw new Error('foo should be null');
                }
                try {
                    exotic.foo = {}
                } catch(e) {
                    if (e?.toString() !== 'Properties are read-only') {
                        throw new Error('wrong error message: ' + e?.toString());
                    }
                }
                if (exotic.foo !== null) {
                    throw new Error('foo should be null');
                }
                exotic.i = 42;
                if (exotic.hello === 42) {
                    throw new Error('i should be 42');
                }
                assert(exotic?.toString() === 'class Exotic { [native code] }', `exotic.toString() should be 'class Exotic { [native code] }' but is ${exotic?.toString()}`);
                assert('i' in exotic, 'i should be in exotic');
                assert('hello' in exotic, 'hello should be in exotic');
                assert(!('foo' in exotic), 'foo should not be in exotic');

                try {
                    delete exotic.i;
                } catch(e) {
                    if (e?.toString() !== 'Properties cannot be deleted') {
                        throw new Error('wrong error message: ' + e?.toString());
                    }
                }

                let resp = []
                for (let [objKey, value] of exotic) {
                    if (objKey !== 'i' && objKey !== 'hello') {
                        throw new Error('only i and hello should be enumerable, got ' + objKey);
                    }
                    resp.push(`${objKey}:${value}`);
                }

                assert(resp.toString() === 'hello:1292,i:43', `${resp.toString()} with length ${resp.length} should be [] as properties are not enumerable`);

                // Test Object.getOwnPropertyNames() (uses get_own_property_names)
                let ownNames = Object.getOwnPropertyNames(exotic);
                assert(ownNames.length === 2, `getOwnPropertyNames should return 2, got ${ownNames.length}`);
                assert(ownNames.includes('hello'), 'getOwnPropertyNames should include hello');
                assert(ownNames.includes('i'), 'getOwnPropertyNames should include i');

                // Test Object.keys() (uses get_own_property_names + get_own_property)
                let keys = Object.keys(exotic);
                assert(keys.length === 2, `Object.keys should return 2 keys, got ${keys.length}`);

                // Test Object.getOwnPropertyDescriptor() (uses get_own_property)
                let desc = Object.getOwnPropertyDescriptor(exotic, 'hello');
                assert(desc !== undefined, 'descriptor for hello should exist');
                assert(desc.value === 'world', `descriptor value should be world, got ${desc.value}`);
                assert(desc.configurable === true, 'hello should be configurable');
                assert(desc.enumerable === true, 'hello should be enumerable');
                assert(desc.writable === false, 'hello should not be writable');

                // Non-existent property returns undefined descriptor
                assert(Object.getOwnPropertyDescriptor(exotic, 'nonexistent') === undefined, 'nonexistent should be undefined');

                exotic.hello
            ",
                )
                .catch(&ctx)
                .unwrap();

        assert_eq!(v, "world");
    })
}

struct Thing {}
impl<'js> JsClass<'js> for Thing {
    const NAME: &'static str = "Thing";
    type Mutable = Writable;
    fn prototype(ctx: &Ctx<'js>) -> Result<Option<Object<'js>>> {
        let proto = Object::new(ctx.clone())?;
        Ok(Some(proto))
    }
    fn constructor(ctx: &Ctx<'js>) -> Result<Option<Constructor<'js>>> {
        let constr = Constructor::new_class::<Thing, _, _>(ctx.clone(), || Thing {})?;
        Ok(Some(constr))
    }
}
impl<'js> IntoJs<'js> for Thing {
    fn into_js(self, ctx: &Ctx<'js>) -> Result<Value<'js>> {
        let cls = Class::<Self>::instance(ctx.clone(), self)?;
        IntoJs::into_js(cls, ctx)
    }
}
impl<'js> Trace<'js> for Thing {
    fn trace<'a>(&self, _tracer: Tracer<'a, 'js>) {}
}
unsafe impl<'js> JsLifetime<'js> for Thing {
    type Changed<'to> = Thing;
}

fn check(ctx: &Context) -> Vec<bool> {
    ctx.with(|c| {
        Class::<Thing>::define(&c.globals()).unwrap();
        let t = Class::instance(c.clone(), Thing {}).unwrap();
        c.globals().set("t", t).unwrap();
        c.globals()
            .set("f", Function::new(c.clone(), || 1).unwrap())
            .unwrap();
        c.eval(
            "[
                    Object.getPrototypeOf(Thing.prototype) === Object.prototype,
                    Object.getPrototypeOf(t) === Thing.prototype,
                    t instanceof Thing,
                    t instanceof Object,
                    Object.getPrototypeOf(f) === Function.prototype,
                    f instanceof Function,
                ]",
        )
        .unwrap()
    })
}

#[test]
fn ensure_correct_class_prototypes() {
    let rt = Runtime::new().unwrap();
    let a = Context::full(&rt).unwrap();
    let b = Context::full(&rt).unwrap();
    assert!(check(&a).iter().all(|x| *x));
    assert!(check(&b).iter().all(|x| *x));
}

/// A value in the engine's memory and one that needs more than it aligns to are both found,
/// dropped once, and told from another class.
#[test]
fn values_live_with_their_objects() {
    macro_rules! class {
        ($name:ident, $align:literal) => {
            #[repr(align($align))]
            struct $name(u64, Arc<AtomicI32>);

            impl Drop for $name {
                fn drop(&mut self) {
                    self.1.fetch_add(1, Ordering::SeqCst);
                }
            }
            impl<'js> Trace<'js> for $name {
                fn trace<'a>(&self, _tracer: Tracer<'a, 'js>) {}
            }
            unsafe impl<'js> JsLifetime<'js> for $name {
                type Changed<'to> = $name;
            }
            impl<'js> JsClass<'js> for $name {
                const NAME: &'static str = stringify!($name);
                type Mutable = Readable;
                fn constructor(_ctx: &Ctx<'js>) -> Result<Option<Constructor<'js>>> {
                    Ok(None)
                }
            }
        };
    }
    class!(Usual, 8);
    class!(Wide, 64);

    let dropped = Arc::new(AtomicI32::new(0));
    test_with(|ctx| {
        for index in 0..100 {
            let usual = Class::instance(ctx.clone(), Usual(index, dropped.clone())).unwrap();
            let wide = Class::instance(ctx.clone(), Wide(index, dropped.clone())).unwrap();
            assert_eq!((usual.borrow().0, wide.borrow().0), (index, index));
            assert_eq!(core::ptr::from_ref(&*wide.borrow()) as usize % 64, 0);
            assert!(!usual.as_inner().instance_of::<Wide>());
            assert!(!wide.as_inner().instance_of::<Usual>());
        }
    });
    assert_eq!(dropped.load(Ordering::SeqCst), 200);
}

/// What `new` makes has the prototype of what it was called on, whichever that is.
#[test]
fn constructed_prototypes() {
    test_with(|ctx| {
        let made = Constructor::new_class::<Thing, _, _>(ctx.clone(), || Thing {}).unwrap();
        ctx.globals().set("Thing", made).unwrap();
        fn plain(ctx: Ctx<'_>) -> Result<Object<'_>> {
            Object::new(ctx)
        }
        let other = Constructor::new_class::<Thing, _, _>(ctx.clone(), plain);
        ctx.globals().set("Plain", other.unwrap()).unwrap();
        let held: Vec<bool> = ctx
            .eval(
                "class More extends Thing {}
                 function Other() {}
                 const is = (made, by) => Object.getPrototypeOf(made) === by.prototype;
                 [
                     is(new Thing(), Thing),
                     is(new More(), More),
                     is(Reflect.construct(Thing, [], Other), Other),
                     is(new Plain(), Plain),
                     Thing.length === 0 && Thing.name === 'Thing',
                 ]",
            )
            .catch(&ctx)
            .unwrap();
        assert_eq!(held, [true; 5]);
    });
}

/// With and without something captured, and whatever it is called with.
#[test]
fn functions_with_and_without_captures() {
    test_with(|ctx| {
        let count = Arc::new(AtomicI32::new(0));
        let counts = count.clone();
        let plain = Function::new(ctx.clone(), |a: i32, b: i32| a + b).unwrap();
        let with = Function::new(ctx.clone(), move |a: i32| {
            counts.fetch_add(a, Ordering::SeqCst);
        });
        ctx.globals().set("plain", plain).unwrap();
        ctx.globals().set("held", with.unwrap()).unwrap();
        let held: Vec<bool> = ctx
            .eval(
                "const refused = (call) => { try { call(); return false } catch (e) { return true } };
                 held(3); held(4);
                 [
                     plain(1, 2) === 3,
                     plain.length === 2,
                     refused(() => plain(1)),
                     refused(() => new plain(1, 2)),
                     plain.bind(null, 1)(2) === 3,
                     Reflect.apply(plain, null, [4, 5]) === 9,
                 ]",
            )
            .catch(&ctx)
            .unwrap();
        assert_eq!(held, [true; 6]);
        assert_eq!(count.load(Ordering::SeqCst), 7);
        assert_eq!(Arc::strong_count(&count), 2);
    });
}

/// A function made without a name has that of the property it becomes, and one that has a name
/// or is in use already keeps what it has.
#[test]
fn functions_are_named_by_where_they_go() {
    test_with(|ctx| {
        let on = Object::new(ctx.clone()).unwrap();
        let used = Function::new(ctx.clone(), || 1).unwrap();
        on.set("used", used.clone()).unwrap();
        on.set("again", used).unwrap();
        on.set("plain", Function::new(ctx.clone(), || 1)).unwrap();
        let text = std::string::String::from("held");
        let held = Function::new(ctx.clone(), move || text.clone());
        on.set("closure", held).unwrap();
        let named = Function::new(ctx.clone(), || 1).unwrap().with_name("own");
        on.set("named", named).unwrap();
        on.prop("both", Accessor::new(|| 1, |_: i32| {})).unwrap();
        on.prop(
            PredefinedAtom::SymbolIterator,
            Function::new(ctx.clone(), || 1),
        )
        .unwrap();
        for (key, bare) in [
            ("bare", Function::new(ctx.clone(), || 1).unwrap()),
            ("bareClosure", {
                let text = std::string::String::from("held");
                Function::new(ctx.clone(), move || text.clone()).unwrap()
            }),
        ] {
            bare.remove(PredefinedAtom::Name).unwrap();
            on.set(key, bare).unwrap();
        }
        let script: Function = ctx.eval("(() => () => {})()").unwrap();
        on.set("script", script).unwrap();
        ctx.globals().set("on", on).unwrap();
        let names: std::string::String = ctx
            .eval(
                "const both = Object.getOwnPropertyDescriptor(on, 'both');
                 [on.used, on.again, on.plain, on.closure, on.named, both.get, both.set,
                  on[Symbol.iterator], on.script, on.bare, on.bareClosure]
                     .map((made) => Object.hasOwn(made, 'name') ? made.name : 'none').join()",
            )
            .catch(&ctx)
            .unwrap();
        assert_eq!(
            names,
            ",,plain,closure,own,get both,set both,[Symbol.iterator],,none,none"
        );
    });
}

/// The content of an `Rc` is freed neither while another owner holds it, nor kept in a cycle
/// that is its only owner.
#[test]
fn trace_shared_pointer() {
    use std::{cell::Cell, rc::Rc};

    struct Holder<'js> {
        value: Rc<Object<'js>>,
        dropped: Rc<Cell<u32>>,
    }

    impl Drop for Holder<'_> {
        fn drop(&mut self) {
            self.dropped.set(self.dropped.get() + 1);
        }
    }

    impl<'js> Trace<'js> for Holder<'js> {
        fn trace<'a>(&self, tracer: Tracer<'a, 'js>) {
            self.value.trace(tracer)
        }
    }

    unsafe impl<'js> JsLifetime<'js> for Holder<'js> {
        type Changed<'to> = Holder<'to>;
    }

    impl<'js> JsClass<'js> for Holder<'js> {
        const NAME: &'static str = "Holder";

        type Mutable = Readable;

        fn prototype(ctx: &Ctx<'js>) -> Result<Option<Object<'js>>> {
            Ok(Some(Object::new(ctx.clone())?))
        }

        fn constructor(_ctx: &Ctx<'js>) -> Result<Option<Constructor<'js>>> {
            Ok(None)
        }
    }

    fn hold<'js>(value: &Rc<Object<'js>>, dropped: &Rc<Cell<u32>>) -> Class<'js, Holder<'js>> {
        let holder = Holder {
            value: value.clone(),
            dropped: dropped.clone(),
        };
        Class::instance(value.ctx().clone(), holder).unwrap()
    }

    test_with(|ctx| {
        let dropped = Rc::new(Cell::new(0));
        let keep: Object = ctx.eval("({ x: { y: 'hello' } })").unwrap();
        let shared = Rc::new(keep.clone());
        let cycle = Object::new(ctx.clone()).unwrap();
        for name in ["a", "b"] {
            cycle.set(name, hold(&shared, &dropped)).unwrap();
        }
        drop(shared);
        cycle.set("me", cycle.clone()).unwrap();
        drop(cycle);
        ctx.run_gc();
        ctx.eval::<(), _>("globalThis.junk = Array.from({ length: 10000 }, (_, i) => ({ z: { q: 'A' + i } })); undefined")
            .unwrap();
        let text = ctx.json_stringify(keep).unwrap().unwrap();
        assert_eq!(text.to_string().unwrap(), r#"{"x":{"y":"hello"}}"#);

        dropped.set(0);
        let own = Object::new(ctx.clone()).unwrap();
        own.set("holder", hold(&Rc::new(own.clone()), &dropped))
            .unwrap();
        drop(own);
        assert_eq!(dropped.get(), 0);
        ctx.run_gc();
        assert_eq!(dropped.get(), 1);
    });
}
