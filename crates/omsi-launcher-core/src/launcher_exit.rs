/// The web view did not start (WebView2 or WebKitGTK refused the window).
pub const WEBVIEW_FAILED: i32 = 3;
/// Windows has no usable WebView2 runtime (none registered, or its files are gone).
pub const WEBVIEW_MISSING: i32 = 4;
/// Set by a launcher started on its own when it hands the failure to the game program:
/// what went wrong, in English, for the guard's message.
pub const FAILED_ENV: &str = "OPENOMSI_LAUNCHER_FAILED";
