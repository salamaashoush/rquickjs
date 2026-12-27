pub use ::core::ffi::{c_char, c_int, c_uint, c_void};

pub type JSValueConst = JSValue;

pub const JS_NULL: JSValue = JS_MKVAL(JS_TAG_NULL, 0);
pub const JS_UNDEFINED: JSValue = JS_MKVAL(JS_TAG_UNDEFINED, 0);
pub const JS_FALSE: JSValue = JS_MKVAL(JS_TAG_BOOL, 0);
pub const JS_TRUE: JSValue = JS_MKVAL(JS_TAG_BOOL, 1);
pub const JS_EXCEPTION: JSValue = JS_MKVAL(JS_TAG_EXCEPTION, 0);
pub const JS_UNINITIALIZED: JSValue = JS_MKVAL(JS_TAG_UNINITIALIZED, 0);

#[inline]
pub unsafe fn JS_VALUE_HAS_REF_COUNT(v: JSValue) -> bool {
    JS_VALUE_GET_TAG(v) as c_uint >= JS_TAG_FIRST as c_uint
}

#[inline]
pub unsafe fn JS_IsNumber(v: JSValue) -> bool {
    let tag = JS_VALUE_GET_TAG(v);
    tag == JS_TAG_INT || JS_TAG_IS_FLOAT64(tag)
}

#[inline]
pub unsafe fn JS_IsInt(v: JSValue) -> bool {
    let tag = JS_VALUE_GET_TAG(v);
    tag == JS_TAG_INT
}

#[inline]
pub unsafe fn JS_IsBigInt(v: JSValue) -> bool {
    let tag = JS_VALUE_GET_TAG(v);
    tag == JS_TAG_BIG_INT || tag == JS_TAG_SHORT_BIG_INT
}

#[inline]
pub unsafe fn JS_IsBool(v: JSValue) -> bool {
    let tag = JS_VALUE_GET_TAG(v);
    tag == JS_TAG_BOOL
}

#[inline]
pub unsafe fn JS_IsNull(v: JSValue) -> bool {
    let tag = JS_VALUE_GET_TAG(v);
    tag == JS_TAG_NULL
}

#[inline]
pub unsafe fn JS_IsUndefined(v: JSValue) -> bool {
    let tag = JS_VALUE_GET_TAG(v);
    tag == JS_TAG_UNDEFINED
}

#[inline]
pub unsafe fn JS_IsException(v: JSValue) -> bool {
    let tag = JS_VALUE_GET_TAG(v);
    tag == JS_TAG_EXCEPTION
}

#[inline]
pub unsafe fn JS_IsUninitialized(v: JSValue) -> bool {
    let tag = JS_VALUE_GET_TAG(v);
    tag == JS_TAG_UNINITIALIZED
}

#[inline]
pub unsafe fn JS_IsString(v: JSValue) -> bool {
    let tag = JS_VALUE_GET_TAG(v);
    tag == JS_TAG_STRING || tag == JS_TAG_STRING_ROPE
}

#[inline]
pub unsafe fn JS_IsSymbol(v: JSValue) -> bool {
    let tag = JS_VALUE_GET_TAG(v);
    tag == JS_TAG_SYMBOL
}

#[inline]
pub unsafe fn JS_IsObject(v: JSValue) -> bool {
    let tag = JS_VALUE_GET_TAG(v);
    tag == JS_TAG_OBJECT
}

#[inline]
pub unsafe fn JS_ToCString(ctx: *mut JSContext, val: JSValue) -> *const c_char {
    // Type her can differ depending on architecture.
    #[allow(clippy::useless_conversion)]
    JS_ToCStringLen2(ctx, ptr::null_mut(), val, (false).into())
}
#[inline]
pub unsafe fn JS_ToCStringLen(
    ctx: *mut JSContext,
    plen: *mut usize,
    val: JSValue,
) -> *const c_char {
    // Type her can differ depending on architecture.
    #[allow(clippy::useless_conversion)]
    JS_ToCStringLen2(ctx, plen as _, val, (false).into())
}

#[inline]
pub fn JS_NewFloat64(d: f64) -> JSValue {
    union U {
        d: f64,
        u: u64,
    }

    let u = U { d };
    let val = d as i32;
    let t = U { d: val as f64 };
    /* -0 cannot be represented as integer, so we compare the bit
    representation */
    if unsafe { u.u == t.u } {
        JS_MKVAL(JS_TAG_INT, val)
    } else {
        __JS_NewFloat64(d)
    }
}

mod counted {
    use super::{JSContext, JSValue};

    extern "C" {
        pub fn JS_FreeValue(ctx: *mut JSContext, v: JSValue);
        pub fn JS_FreeContext(ctx: *mut JSContext);
    }
}

#[inline(always)]
unsafe fn ref_count(of: *mut c_void) -> *mut c_int {
    of.cast::<u8>()
        .sub(JS_REF_COUNT_BEFORE as usize)
        .cast::<c_int>()
}

/// Take a reference of a value, without a call into the engine.
#[inline(always)]
pub unsafe fn JS_DupValue(_ctx: *mut JSContext, v: JSValueConst) -> JSValue {
    if JS_VALUE_HAS_REF_COUNT(v) {
        *ref_count(JS_VALUE_GET_PTR(v)) += 1;
    }
    v
}

/// Give a reference of a value back. Only the last one is the engine's matter.
#[inline(always)]
pub unsafe fn JS_FreeValue(ctx: *mut JSContext, v: JSValue) {
    if JS_VALUE_HAS_REF_COUNT(v) {
        let count = ref_count(JS_VALUE_GET_PTR(v));
        if *count > 1 {
            *count -= 1;
        } else {
            counted::JS_FreeValue(ctx, v);
        }
    }
}

#[inline(always)]
pub unsafe fn JS_DupContext(ctx: *mut JSContext) -> *mut JSContext {
    *ref_count(ctx.cast()) += 1;
    ctx
}

#[inline(always)]
pub unsafe fn JS_FreeContext(ctx: *mut JSContext) {
    let count = ref_count(ctx.cast());
    if *count > 1 {
        *count -= 1;
    } else {
        counted::JS_FreeContext(ctx);
    }
}

/// What `JS_GetOpaque` answers, without a call into the engine.
#[inline(always)]
pub unsafe fn JS_OpaqueOf(v: JSValueConst, class_id: JSClassID) -> *mut c_void {
    if !JS_IsObject(v) {
        return ptr::null_mut();
    }
    let object = JS_VALUE_GET_PTR(v).cast::<u8>();
    let is = object
        .add(JS_OBJECT_CLASS_ID_AT as usize)
        .cast::<u16>()
        .read();
    if JSClassID::from(is) != class_id {
        return ptr::null_mut();
    }
    object
        .add(JS_OBJECT_OPAQUE_AT as usize)
        .cast::<*mut c_void>()
        .read()
}
