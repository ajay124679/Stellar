//! Panel assets, embedded at compile time so the binary is self-contained
//! and the panel works offline. Design tokens are served straight from
//! `design/tokens.css`, the single source of truth.

macro_rules! assets {
    ($($path:literal => $file:literal, $ctype:literal;)*) => {
        pub fn get(path: &str) -> Option<(&'static str, &'static [u8])> {
            match path {
                $($path => Some(($ctype, include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../", $file)))),)*
                _ => None,
            }
        }

        #[cfg(test)]
        pub const ALL: &[&str] = &[$($path),*];
    };
}

assets! {
    "/index.html" => "panel/index.html", "text/html; charset=utf-8";
    "/css/tokens.css" => "design/tokens.css", "text/css; charset=utf-8";
    "/css/app.css" => "panel/css/app.css", "text/css; charset=utf-8";
    "/js/app.js" => "panel/js/app.js", "text/javascript; charset=utf-8";
    "/js/api.js" => "panel/js/api.js", "text/javascript; charset=utf-8";
    "/js/dom.js" => "panel/js/dom.js", "text/javascript; charset=utf-8";
    "/js/motion.js" => "panel/js/motion.js", "text/javascript; charset=utf-8";
    "/js/views.js" => "panel/js/views.js", "text/javascript; charset=utf-8";
    "/js/quick.js" => "panel/js/quick.js", "text/javascript; charset=utf-8";
    "/js/editor.js" => "panel/js/editor.js", "text/javascript; charset=utf-8";
    "/js/plugins.js" => "panel/js/plugins.js", "text/javascript; charset=utf-8";
    "/js/galaxy.js" => "panel/js/galaxy.js", "text/javascript; charset=utf-8";
    "/js/snow.js" => "panel/js/snow.js", "text/javascript; charset=utf-8";
    "/vendor/gsap.min.js" => "panel/vendor/gsap.min.js", "text/javascript; charset=utf-8";
    "/vendor/lenis.min.js" => "panel/vendor/lenis.min.js", "text/javascript; charset=utf-8";
    "/vendor/lenis.css" => "panel/vendor/lenis.css", "text/css; charset=utf-8";
    "/fonts/Geist-Variable.woff2" => "panel/fonts/Geist-Variable.woff2", "font/woff2";
    "/fonts/GeistMono-Variable.woff2" => "panel/fonts/GeistMono-Variable.woff2", "font/woff2";
    "/data/galaxy.sgal" => "panel/data/galaxy.sgal", "application/octet-stream";
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_asset_is_present_and_non_empty() {
        for p in super::ALL {
            let (_, body) = super::get(p).unwrap();
            assert!(!body.is_empty(), "{p} is empty");
        }
        assert!(super::get("/../Cargo.toml").is_none());
    }
}
