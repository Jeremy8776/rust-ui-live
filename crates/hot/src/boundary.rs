//! The [`boundaries!`](crate::boundaries) macro and its parts.
//!
//! Invariants:
//! - Without the `hotpatch` feature a boundary is exactly the function that was written. No
//!   `inline` is added; write it on the boundary if a caller in another crate needs it.
//! - With it, each boundary becomes two functions: the body in `exported`, and an entry that
//!   calls the body through the patch table. An attribute that decides whether or how the body
//!   compiles must reach both. Every other attribute belongs to the entry, the function that
//!   callers see.

/// Declares hot-patch boundaries. Use it once per module, in a module that is public all the
/// way from the crate root.
///
/// Each boundary is written `pub fn name(arg: Type, ...) -> Return { body }` and is called as
/// an ordinary function. For a method, take the receiver as the first argument and forward to
/// it. Arguments are plain names, without patterns or `mut`. Generic functions and
/// `impl Trait` are not supported, because neither has one exported symbol.
///
/// With the `hotpatch` feature the body is compiled into `exported::name`, a `pub` function
/// that is never inlined, and `name` calls it through the patch table.
///
/// # Attributes
///
/// `cfg`, `cfg_attr` and the lint attributes (`allow`, `expect`, `warn`, `deny`, `forbid`)
/// apply to the body and to `name`, so a boundary can be left out on some platforms. Any other
/// attribute, such as a doc comment, `inline` or `must_use`, applies to `name` only. For an
/// attribute that changes how the body itself compiles, such as `track_caller` or
/// `target_feature`, put it on a function that the boundary calls. Do not put `inline` or a
/// symbol name (`no_mangle`, `export_name`) inside `cfg_attr`: the macro cannot see it there,
/// and it would reach the body. With the `hotpatch` feature an unmet `expect` is not reported.
///
/// The macro cannot see whether the module itself is public. If it is not, the function can
/// still lose its public symbol; the check that runs when the app starts reports that case
/// (see [`unpatchable_boundaries`](crate::unpatchable_boundaries)).
///
/// A boundary that is not `pub` is rejected at compile time:
///
/// ```compile_fail
/// pub mod live {
///     rust_ui_live_hot::boundaries! {
///         pub(crate) fn page(value: u32) -> u32 { value }
///     }
/// }
/// ```
#[macro_export]
macro_rules! boundaries {
    ($(
        $(#[$($meta:tt)*])*
        $vis:ident $keyword:ident $name:ident $args:tt $(-> $ret:ty)? $body:block
    )+) => {
        $( $crate::__must_be_pub_fn!($vis $keyword $name); )+
        $crate::__boundaries! {
            $( $(#[$($meta)*])* $vis $keyword $name $args $(-> $ret)? $body )+
        }
    };
    ($($other:tt)*) => {
        compile_error!(
            "write each boundary as `pub fn name(arg: Type, ...) -> Return { body }`: \
             plain argument names, no generics, and `pub` so the function has a public symbol"
        );
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __must_be_pub_fn {
    (pub fn $name:ident) => {};
    ($vis:ident $keyword:ident $name:ident) => {
        compile_error!(concat!(
            "boundary `",
            stringify!($name),
            "` must be `pub fn`: only an exported function can be hot-patched"
        ));
    };
}

/// Live version: the body is an exported function, the entry calls it through the patch table.
#[cfg(feature = "hotpatch")]
#[doc(hidden)]
#[macro_export]
macro_rules! __boundaries {
    ($(
        $(#[$($meta:tt)*])*
        $vis:ident $keyword:ident $name:ident $args:tt $(-> $ret:ty)? $body:block
    )+) => {
        #[doc(hidden)]
        pub mod exported {
            #[allow(unused_imports)]
            use super::*;
            $(
                $crate::__exported! {
                    [$(#[$($meta)*])*] [] $vis $keyword $name $args $(-> $ret)? $body
                }
            )+
        }
        $( $crate::__entry! { [$(#[$($meta)*])*] $name $args [$($ret)?] } )+
    };
}

/// The exported body: `[attributes to sort] [attributes kept] function`.
///
/// An `expect` is on two functions, and one of them need not raise the lint. So neither
/// reports an unmet one; the plain build does.
#[cfg(feature = "hotpatch")]
#[doc(hidden)]
#[macro_export]
macro_rules! __exported {
    ([] [$($kept:tt)*] $($function:tt)*) => {
        #[inline(never)]
        #[allow(unfulfilled_lint_expectations)]
        $($kept)*
        $($function)*
    };
    // Each line of a doc comment is one attribute, and each step below is one level of macro
    // recursion. Eight at a time keeps a long comment under the compiler's limit of 128.
    ([
        #[doc $($a:tt)*] #[doc $($b:tt)*] #[doc $($c:tt)*] #[doc $($d:tt)*]
        #[doc $($e:tt)*] #[doc $($f:tt)*] #[doc $($g:tt)*] #[doc $($h:tt)*]
        $($more:tt)*
    ] $($rest:tt)*) => {
        $crate::__exported! { [$($more)*] $($rest)* }
    };
    ([#[cfg $($value:tt)*] $($more:tt)*] [$($kept:tt)*] $($function:tt)*) => {
        $crate::__exported! { [$($more)*] [$($kept)* #[cfg $($value)*]] $($function)* }
    };
    ([#[cfg_attr $($value:tt)*] $($more:tt)*] [$($kept:tt)*] $($function:tt)*) => {
        $crate::__exported! { [$($more)*] [$($kept)* #[cfg_attr $($value)*]] $($function)* }
    };
    ([#[allow $($value:tt)*] $($more:tt)*] [$($kept:tt)*] $($function:tt)*) => {
        $crate::__exported! { [$($more)*] [$($kept)* #[allow $($value)*]] $($function)* }
    };
    ([#[expect $($value:tt)*] $($more:tt)*] [$($kept:tt)*] $($function:tt)*) => {
        $crate::__exported! { [$($more)*] [$($kept)* #[expect $($value)*]] $($function)* }
    };
    ([#[warn $($value:tt)*] $($more:tt)*] [$($kept:tt)*] $($function:tt)*) => {
        $crate::__exported! { [$($more)*] [$($kept)* #[warn $($value)*]] $($function)* }
    };
    ([#[deny $($value:tt)*] $($more:tt)*] [$($kept:tt)*] $($function:tt)*) => {
        $crate::__exported! { [$($more)*] [$($kept)* #[deny $($value)*]] $($function)* }
    };
    ([#[forbid $($value:tt)*] $($more:tt)*] [$($kept:tt)*] $($function:tt)*) => {
        $crate::__exported! { [$($more)*] [$($kept)* #[forbid $($value)*]] $($function)* }
    };
    // Everything else stays on the entry only.
    ([#[$($other:tt)*] $($more:tt)*] $($rest:tt)*) => {
        $crate::__exported! { [$($more)*] $($rest)* }
    };
}

#[cfg(feature = "hotpatch")]
#[doc(hidden)]
#[macro_export]
macro_rules! __entry {
    ([$($attributes:tt)*] $name:ident ( $($arg:ident : $ty:ty),* $(,)? ) [$($ret:ty)?]) => {
        #[allow(unfulfilled_lint_expectations)]
        $($attributes)*
        pub fn $name($($arg: $ty),*) $(-> $ret)? {
            $crate::call(
                concat!(module_path!(), "::", stringify!($name)),
                exported::$name as fn($($ty),*) $(-> $ret)?,
                ($($arg,)*),
            )
        }
    };
}

/// Plain version: each boundary is exactly the function that was written.
#[cfg(not(feature = "hotpatch"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __boundaries {
    ($(
        $(#[$($meta:tt)*])*
        $vis:ident $keyword:ident $name:ident $args:tt $(-> $ret:ty)? $body:block
    )+) => {
        $(
            $(#[$($meta)*])*
            $vis $keyword $name $args $(-> $ret)? $body
        )+
    };
}

#[cfg(test)]
mod tests {
    pub struct Pane {
        pub drawn: Vec<String>,
    }
    impl Pane {
        fn row(&mut self, text: &str) -> usize {
            self.drawn.push(text.to_owned());
            self.drawn.len()
        }
    }

    pub mod live {
        use super::Pane;
        crate::boundaries! {
            pub fn nothing() {}
            pub fn row(this: &mut Pane, text: &str) -> usize { this.row(text) }
            pub fn page(this: &mut Pane) {
                nothing();
                row(this, "one");
                row(this, "two");
            }
        }
    }

    #[test]
    fn boundaries_cover_methods_free_functions_and_nesting() {
        let mut pane = Pane { drawn: vec![] };
        live::nothing();
        live::page(&mut pane);
        assert_eq!(live::row(&mut pane, "three"), 3);
        assert_eq!(pane.drawn, ["one", "two", "three"]);
    }

    /// That this module compiles is most of the test: the bodies under `cfg(false)` name things
    /// that do not exist, and a lint attribute that misses one of the functions is an error.
    #[deny(
        unfulfilled_lint_expectations,
        unused_attributes,
        unused_mut,
        unused_variables
    )]
    pub mod attributes {
        crate::boundaries! {
            #[cfg(false)]
            pub fn absent(window: no_such_platform::Window) { no_such_platform::draw(window) }

            /// One name, with a body for each platform.
            #[cfg(false)]
            pub fn platform() -> &'static str { no_such_platform::name() }
            /// One name, with a body for each platform.
            #[cfg(true)]
            pub fn platform() -> &'static str { "this one" }

            #[allow(unused_variables)]
            pub fn allowed(spare: u32) -> u32 { 1 }
            #[cfg_attr(true, allow(unused_variables))]
            pub fn allowed_by_cfg_attr(spare: u32) -> u32 { 2 }
            #[expect(unused_mut, reason = "only the body raises it")]
            pub fn expected() -> u32 { let mut value = 2; value + 1 }

            /// Line 1 of a comment that is longer than one step of the macro.
            /// Line 2.
            /// Line 3.
            /// Line 4.
            /// Line 5.
            /// Line 6.
            /// Line 7.
            /// Line 8.
            /// Line 9.
            #[inline]
            #[must_use]
            #[allow(unused_variables)]
            pub fn mixed(spare: u32) -> u32 { 4 }
        }
    }

    #[test]
    fn cfg_and_lint_attributes_apply_to_the_whole_boundary() {
        assert_eq!(attributes::platform(), "this one");
        assert_eq!(attributes::allowed(0), 1);
        assert_eq!(attributes::allowed_by_cfg_attr(0), 2);
        assert_eq!(attributes::expected(), 3);
        assert_eq!(attributes::mixed(0), 4);
    }
}
