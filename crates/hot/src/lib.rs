//! Hot-patch boundaries for UI code, including UI code in a library crate.
//!
//! A boundary is a function the running app calls through the patch table, so a newer body
//! runs on the next call while app state stays in memory. Patching is done by Dioxus
//! `subsecond` under `dx serve --hot-patch`.
//!
//! Why this crate exists: on Windows, dx maps old code to new code by PDB public symbol. A
//! function with internal linkage (private, `pub(crate)`, or `pub` in a private module) has no
//! public symbol. A boundary that names one is never remapped: the patch compiles and loads,
//! and the screen does not change. [`boundaries!`] declares boundaries that the compiler must
//! export, and the app checks at startup that each boundary it calls really has one.
//!
//! ```
//! pub struct Counter(pub u32);
//! impl Counter {
//!     fn bump(&mut self, by: u32) -> u32 {
//!         self.0 += by;
//!         self.0
//!     }
//! }
//!
//! pub mod live {
//!     use super::Counter;
//!     rust_ui_live_hot::boundaries! {
//!         /// A free function.
//!         pub fn double(value: u32) -> u32 { value * 2 }
//!         /// A method: take the receiver as the first argument.
//!         pub fn bump(this: &mut Counter, by: u32) -> u32 { this.bump(by) }
//!     }
//! }
//!
//! fn main() {
//!     let mut counter = Counter(1);
//!     assert_eq!(live::bump(&mut counter, live::double(2)), 5);
//! }
//! ```
//!
//! Without the `hotpatch` feature every boundary is the plain function you wrote, and
//! [`connect`] and [`report_boundaries_to`] do nothing. No `unsafe` is needed in your crate.
//!
//! Invariants:
//! - `cfg(feature = "hotpatch")` is only ever tested inside this crate. The macros come in two
//!   versions chosen here, so an adopter needs no `cfg` of their own.
//! - The registry is reached only through non-generic functions of this crate. Patched code
//!   then calls into the one registry in the executable instead of a copy of its own.
//! - The check reads files and never fails the app: every error ends as "unchecked".

#[cfg(any(feature = "hotpatch", test))]
mod pdb;
#[cfg(any(feature = "hotpatch", test))]
mod pe;
#[cfg(any(feature = "hotpatch", test))]
mod registry;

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
/// The macro cannot see whether the module itself is public. If it is not, the function can
/// still lose its public symbol; the check that runs when the app starts reports that case
/// (see [`unpatchable_boundaries`]).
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
        $(#[$meta:meta])*
        $vis:ident $keyword:ident $name:ident $args:tt $(-> $ret:ty)? $body:block
    )+) => {
        $( $crate::__must_be_pub_fn!($vis $keyword $name); )+
        $crate::__boundaries! {
            $( $(#[$meta])* $vis $keyword $name $args $(-> $ret)? $body )+
        }
    };
    ($($other:tt)*) => {
        compile_error!(
            "write each boundary as `pub fn name(arg: Type, ...) -> Return { body }`:              plain argument names, no generics, and `pub` so the function has a public symbol"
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
        $(#[$meta:meta])*
        $vis:ident $keyword:ident $name:ident $args:tt $(-> $ret:ty)? $body:block
    )+) => {
        #[doc(hidden)]
        pub mod exported {
            #[allow(unused_imports)]
            use super::*;
            $(
                #[inline(never)]
                $vis $keyword $name $args $(-> $ret)? $body
            )+
        }
        $( $crate::__entry! { [$(#[$meta])*] $name $args [$($ret)?] } )+
    };
}

#[cfg(feature = "hotpatch")]
#[doc(hidden)]
#[macro_export]
macro_rules! __entry {
    ([$(#[$meta:meta])*] $name:ident ( $($arg:ident : $ty:ty),* $(,)? ) [$($ret:ty)?]) => {
        $(#[$meta])*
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
        $(#[$meta:meta])*
        $vis:ident $keyword:ident $name:ident $args:tt $(-> $ret:ty)? $body:block
    )+) => {
        $(
            $(#[$meta])*
            #[inline]
            $vis $keyword $name $args $(-> $ret)? $body
        )+
    };
}

#[cfg(feature = "hotpatch")]
mod live {
    use crate::registry::{Registry, Verdict};
    use std::sync::{Arc, Mutex, Once};

    static REGISTRY: Mutex<Registry> = Mutex::new(Registry::new());
    static CHECK: Once = Once::new();

    fn write(registry: &Registry) {
        let exe = std::env::current_exe().unwrap_or_default();
        // A report that cannot be written only weakens the check; it must not stop the app.
        let _ = registry.write(&exe.to_string_lossy(), std::process::id());
    }

    fn warn(label: &str, verdict: &Verdict) {
        if let Verdict::Unpatchable(reason) = verdict {
            eprintln!(
                "rust-ui-live: boundary `{label}` cannot be hot-patched: {reason}. Edits under it \
                 will not appear until a restart. Declare it with `rust_ui_live_hot::boundaries!` \
                 in a module that is public from the crate root."
            );
        }
    }

    /// Reads this executable's public symbols once, off the UI thread, then judges every
    /// boundary seen so far. Without an exported `main` dx did not build this process, nothing
    /// will be patched, and there is nothing to check.
    fn start_check() {
        CHECK.call_once(|| {
            let main_address = subsecond::aslr_reference() as u64;
            std::thread::spawn(move || {
                let symbols = if main_address == 0 {
                    Err("this process was not started by dx serve --hot-patch".to_owned())
                } else {
                    load_symbols()
                };
                if let Ok(mut registry) = REGISTRY.lock() {
                    registry.symbols_loaded(symbols, main_address);
                    for entry in registry.entries() {
                        warn(entry.label, &entry.verdict);
                    }
                    write(&registry);
                }
            });
        });
    }

    fn load_symbols() -> Result<crate::pdb::Publics, String> {
        let open = |path: &std::path::Path| {
            std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))
        };
        let exe = std::env::current_exe().map_err(|error| error.to_string())?;
        let wanted = crate::pe::pdb_ref(&mut open(&exe)?)?;
        let mut last = format!("{} was not found", wanted.path.display());
        for path in crate::pe::candidates(&exe, &wanted.path) {
            let mut file = std::io::BufReader::new(open(&path)?);
            match crate::pdb::read(&mut file, &wanted.identity) {
                Ok(publics) => return Ok(publics),
                Err(error) => last = format!("{}: {error}", path.display()),
            }
        }
        Err(last)
    }

    pub fn connect(on_patch: impl Fn() + Send + Sync + 'static) {
        start_check();
        dioxus_devtools::connect_subsecond();
        subsecond::register_handler(Arc::new(move || {
            if let Ok(mut registry) = REGISTRY.lock() {
                registry.patched();
            }
            on_patch();
        }));
    }

    pub fn report_boundaries_to(path: std::path::PathBuf) {
        if let Ok(mut registry) = REGISTRY.lock() {
            registry.report_to(path);
            write(&registry);
        }
    }

    pub fn unpatchable_boundaries() -> Vec<&'static str> {
        REGISTRY.lock().map_or_else(
            |_| vec![],
            |registry| {
                let unpatchable = |entry: &&crate::registry::Entry| {
                    matches!(entry.verdict, Verdict::Unpatchable(_))
                };
                registry
                    .entries()
                    .iter()
                    .filter(unpatchable)
                    .map(|entry| entry.label)
                    .collect()
            },
        )
    }

    #[inline(never)]
    pub fn seen(label: &'static str, address: u64) {
        start_check();
        if let Ok(mut registry) = REGISTRY.lock()
            && registry.seen(label, address)
        {
            if let Some(entry) = registry.entries().last() {
                warn(entry.label, &entry.verdict);
            }
            write(&registry);
        }
    }

    pub fn call<Args, Marker, F>(label: &'static str, function: F, args: Args) -> F::Return
    where
        F: subsecond::HotFunction<Args, Marker>,
    {
        assert!(
            size_of::<F>() == size_of::<fn()>(),
            "boundary `{label}` must be a function pointer: write `my_function as fn(Arg, Arg) -> Return`"
        );
        let mut hot = subsecond::HotFn::current(function);
        seen(label, hot.ptr_address().0);
        hot.call(args)
    }
}

/// Connects to `dx serve --hot-patch` and runs `on_patch` after each applied patch. Call it
/// once at startup; ask your UI for a repaint in `on_patch`. Does nothing without the
/// `hotpatch` feature, or when the app was not started by dx.
#[cfg(feature = "hotpatch")]
pub fn connect(on_patch: impl Fn() + Send + Sync + 'static) {
    live::connect(on_patch);
}

/// Connects to `dx serve --hot-patch` and runs `on_patch` after each applied patch. Call it
/// once at startup; ask your UI for a repaint in `on_patch`. Does nothing without the
/// `hotpatch` feature, or when the app was not started by dx.
#[cfg(not(feature = "hotpatch"))]
pub fn connect(_on_patch: impl Fn() + Send + Sync + 'static) {}

/// Keeps a JSON list of the boundaries called so far at `path`, each marked patchable or not,
/// for `rust-ui-live boundaries`. Does nothing without the `hotpatch` feature.
pub fn report_boundaries_to(path: impl Into<std::path::PathBuf>) {
    #[cfg(feature = "hotpatch")]
    live::report_boundaries_to(path.into());
    #[cfg(not(feature = "hotpatch"))]
    let _ = path.into();
}

/// Calls `function(args...)` through the patch table. `args` is a tuple.
///
/// Prefer [`boundaries!`]. This is for a boundary you pass around as a function pointer.
/// The compiler does not check that `function` has a public symbol: if it is private, edits
/// under it never appear. On Windows the app prints a warning for such a boundary when it is
/// first called, and `rust-ui-live boundaries` lists it; `label` is the name both use. Pass a function pointer (`my_function as fn(Arg) -> Return`), never a closure.
#[cfg(feature = "hotpatch")]
pub fn call<Args, Marker, F>(label: &'static str, function: F, args: Args) -> F::Return
where
    F: subsecond::HotFunction<Args, Marker>,
{
    live::call(label, function, args)
}

/// Calls `function(args...)` through the patch table. `args` is a tuple.
///
/// Prefer [`boundaries!`]. This is for a boundary you pass around as a function pointer.
/// The compiler does not check that `function` has a public symbol: if it is private, edits
/// under it never appear. On Windows the app prints a warning for such a boundary when it is
/// first called, and `rust-ui-live boundaries` lists it; `label` is the name both use. Pass a function pointer (`my_function as fn(Arg) -> Return`), never a closure.
///
/// ```
/// fn add(a: u32, b: u32) -> u32 { a + b }
/// assert_eq!(rust_ui_live_hot::call("add", add as fn(u32, u32) -> u32, (2, 3)), 5);
/// ```
#[cfg(not(feature = "hotpatch"))]
#[inline]
pub fn call<Args, F: Plain<Args>>(_label: &'static str, function: F, args: Args) -> F::Return {
    function.plain(args)
}

/// The labels of boundaries found to have no stable public symbol, so an app can say so on
/// screen. Empty without the `hotpatch` feature, and until the check has run.
pub fn unpatchable_boundaries() -> Vec<&'static str> {
    #[cfg(feature = "hotpatch")]
    return live::unpatchable_boundaries();
    #[cfg(not(feature = "hotpatch"))]
    vec![]
}

/// A function callable with a tuple of arguments. Used by [`call`] when patching is off.
#[cfg(not(feature = "hotpatch"))]
pub trait Plain<Args> {
    type Return;
    fn plain(self, args: Args) -> Self::Return;
}

#[cfg(not(feature = "hotpatch"))]
macro_rules! plain {
    ($($arg:ident),*) => {
        impl<Function, Return, $($arg),*> Plain<($($arg,)*)> for Function
        where
            Function: Fn($($arg),*) -> Return,
        {
            type Return = Return;
            #[inline]
            #[allow(non_snake_case)]
            fn plain(self, ($($arg,)*): ($($arg,)*)) -> Return {
                self($($arg),*)
            }
        }
    };
}
#[cfg(not(feature = "hotpatch"))]
plain!();
#[cfg(not(feature = "hotpatch"))]
plain!(A);
#[cfg(not(feature = "hotpatch"))]
plain!(A, B);
#[cfg(not(feature = "hotpatch"))]
plain!(A, B, C);
#[cfg(not(feature = "hotpatch"))]
plain!(A, B, C, D);
#[cfg(not(feature = "hotpatch"))]
plain!(A, B, C, D, E);
#[cfg(not(feature = "hotpatch"))]
plain!(A, B, C, D, E, G);
#[cfg(not(feature = "hotpatch"))]
plain!(A, B, C, D, E, G, H);
#[cfg(not(feature = "hotpatch"))]
plain!(A, B, C, D, E, G, H, I);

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

    #[cfg(not(feature = "hotpatch"))]
    #[test]
    fn a_function_pointer_boundary_borrows_like_a_plain_call() {
        fn push(pane: &mut Pane, text: &str) {
            pane.drawn.push(text.into());
        }
        let mut pane = Pane { drawn: vec![] };
        crate::call("push", push as fn(&mut Pane, &str), (&mut pane, "x"));
        assert_eq!(pane.drawn, ["x"]);
    }
}
