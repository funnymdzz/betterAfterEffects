//! The native-activity entry point of the Android application.
//!
//! `BaeActivity` loads this library and android-activity calls `android_main` on the
//! thread that runs BAE. The application itself is `bae-shell`, the same code as the
//! desktop binary.

#![cfg(target_os = "android")]

use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::jint;
use winit::platform::android::activity::AndroidApp;

/// Starts BAE in the activity.
#[unsafe(no_mangle)]
pub fn android_main(app: AndroidApp) {
    bae_shell::android::android_main(app);
}

/// `BaeActivity.nativeInput(int kind, String text)`, on Android's UI thread.
#[unsafe(no_mangle)]
extern "system" fn Java_dev_bae_port_BaeActivity_nativeInput<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    kind: jint,
    text: JString<'a>,
) {
    let text: Option<String> = env.get_string(&text).ok().map(Into::into);
    bae_shell::android::input(kind, text.as_deref());
}

/// `BaeActivity.nativeIme(int height)` reports the keyboard inset in dp.
#[unsafe(no_mangle)]
extern "system" fn Java_dev_bae_port_BaeActivity_nativeIme(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    height: jint,
) {
    bae_shell::android::ime_height_changed(height);
}

#[unsafe(no_mangle)]
extern "system" fn Java_dev_bae_port_BaeActivity_nativeLocaleChanged(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    bae_shell::android::locale_changed();
}
