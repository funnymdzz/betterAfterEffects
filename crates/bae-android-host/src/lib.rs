//! Calls the static methods of `dev.bae.port.BaeActivity`.
//!
//! The dialogs block the calling thread until they are closed, as the Mac's and Windows'
//! do. That is BAE's own thread, never Android's UI thread, which draws the dialog; the
//! activity cancels an open dialog before it pauses, so the two never wait for each other.
#![cfg(target_os = "android")]

pub use jni;

use jni::errors::Result;
use jni::objects::{JClass, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};

const ACTIVITY: &str = "dev.bae.port.BaeActivity";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Pick {
    File = 0,
    Files = 1,
    Folder = 2,
    Save = 3,
}

/// The chosen paths; `None` when cancelled. `extensions` without dots, empty: any file.
pub fn pick(
    mode: Pick,
    title: &str,
    extensions: &[String],
    directory: &str,
    file_name: &str,
) -> Option<Vec<String>> {
    let extensions = extensions.join(",");
    let chosen = with(|env, class| {
        let title = env.new_string(title)?;
        let extensions = env.new_string(&extensions)?;
        let directory = env.new_string(directory)?;
        let file_name = env.new_string(file_name)?;
        let result = env
            .call_static_method(
                class,
                "pick",
                "(ILjava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[
                    JValue::Int(mode as i32),
                    JValue::Object(&title),
                    JValue::Object(&extensions),
                    JValue::Object(&directory),
                    JValue::Object(&file_name),
                ],
            )?
            .l()?;
        text(env, result)
    })??;
    Some(chosen.split('\n').map(str::to_owned).collect())
}

/// Shows a message and waits until it is read.
pub fn message(title: &str, body: &str) {
    with(|env, class| {
        let title = env.new_string(title)?;
        let body = env.new_string(body)?;
        env.call_static_method(
            class,
            "message",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[JValue::Object(&title), JValue::Object(&body)],
        )?;
        Ok(())
    });
}

pub fn clipboard_text() -> Option<String> {
    string("clipboardText")
}

/// Prepare a diagnostics bundle and open Android's share sheet without waiting.
pub fn share_diagnostics() {
    with(|env, class| {
        env.call_static_method(class, "shareDiagnostics", "()V", &[])?;
        Ok(())
    });
}

pub fn set_clipboard_text(value: &str) -> bool {
    with(|env, class| {
        let value = env.new_string(value)?;
        env.call_static_method(
            class,
            "setClipboardText",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&value)],
        )?;
        Ok(())
    })
    .is_some()
}

/// Shows or hides the on-screen keyboard. What it types comes back through
/// `BaeActivity.nativeInput`.
pub fn show_keyboard(show: bool) {
    with(|env, class| {
        env.call_static_method(class, "showKeyboard", "(Z)V", &[JValue::Bool(show.into())])?;
        Ok(())
    });
}

/// Request a decimal keypad for a numeric field, or restore the text keyboard.
pub fn set_numeric_keyboard(numeric: bool) {
    with(|env, class| {
        env.call_static_method(
            class,
            "setNumericKeyboard",
            "(Z)V",
            &[JValue::Bool(numeric.into())],
        )?;
        Ok(())
    });
}

/// Fixes the screen direction: 0 landscape, 1 portrait, 2 follow the sensor.
/// One APK carries both layouts, so this only turns the activity.
pub fn set_orientation(mode: i32) {
    with(|env, class| {
        env.call_static_method(class, "setOrientation", "(I)V", &[JValue::Int(mode)])?;
        Ok(())
    });
}

/// The effective Android configuration, including a per-app language override.
pub fn system_locale() -> Option<String> {
    string("systemLocale").filter(|v| !v.is_empty())
}

/// Where Android unpacked the APK's `lib*.so`.
pub fn library_dir() -> Option<String> {
    string("libraryDir")
}

fn string(method: &str) -> Option<String> {
    with(|env, class| {
        let result = env
            .call_static_method(class, method, "()Ljava/lang/String;", &[])?
            .l()?;
        text(env, result)
    })?
}

fn text(env: &mut JNIEnv<'_>, object: JObject<'_>) -> Result<Option<String>> {
    if object.is_null() {
        return Ok(None);
    }
    let object = JString::from(object);
    let value = env.get_string(&object)?;
    Ok(Some(value.into()))
}

/// Runs `f` with the activity's class. `None` (and a line in logcat) if Java threw.
fn with<R>(f: impl FnOnce(&mut JNIEnv<'_>, &JClass<'_>) -> Result<R>) -> Option<R> {
    let android = ndk_context::android_context();
    // SAFETY: android-activity set the process's VM and application before `android_main`.
    let vm = unsafe { JavaVM::from_raw(android.vm().cast()) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let result = env.with_local_frame(32, |env| -> Result<R> {
        // SAFETY: a global reference to the application, alive for the process.
        let context = unsafe { JObject::from_raw(android.context().cast()) };
        // `FindClass` on a native thread sees only the system's classes.
        let loader = env
            .call_method(&context, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
            .l()?;
        let name = env.new_string(ACTIVITY)?;
        let class = env
            .call_method(
                &loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[JValue::Object(&name)],
            )?
            .l()?;
        f(env, &JClass::from(class))
    });
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_describe();
                let _ = env.exception_clear();
            }
            eprintln!("BaeActivity: {error}");
            None
        }
    }
}
