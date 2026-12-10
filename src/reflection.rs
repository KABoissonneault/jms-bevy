//! Reflection registration list macros.
//!
//! Exported with `#[macro_export]` (which places them at the crate root) and
//! re-exported through the crate prelude's `pub use super::*` glob, so
//! modules importing `crate::prelude::*` get them automatically. The lists
//! themselves live in `components::register_reflected`, the single
//! registration site.

/// Lists the unconditionally reflected types to register with the type
/// registry: the types the Tiled→game flow names by class, which must resolve
/// there in every build.
#[macro_export]
macro_rules! register_reflected {
    ($app:ident, $($ty:path),* $(,)?) => {
        $($app.register_type::<$ty>();)*
    };
}

/// Lists the dev-only reflected types to register with the type registry, for
/// the world inspector. Each registration compiles away without the `dev`
/// feature.
#[macro_export]
macro_rules! register_dev_reflected {
    ($app:ident, $($ty:path),* $(,)?) => {
        $(
            #[cfg(feature = "dev")]
            $app.register_type::<$ty>();
        )*
    };
}
