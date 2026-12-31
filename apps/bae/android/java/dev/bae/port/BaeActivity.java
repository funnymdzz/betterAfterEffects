package dev.bae.port;

import android.app.AlertDialog;
import android.app.NativeActivity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.os.Environment;
import android.provider.Settings;
import android.text.InputType;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;

import java.util.concurrent.CountDownLatch;

/**
 * Loads BAE (a NativeActivity) and gives it what only Java has: dialogs, the clipboard, an
 * input connection for the on-screen keyboard. The static methods are called from BAE's own
 * thread (crates/bae-android-host).
 */
public final class BaeActivity extends NativeActivity {
    private static volatile BaeActivity current;

    private KeyboardView keyboard;
    private int imeHeight;
    private boolean numericKeyboard;
    /** Guards the two below: BAE's thread asks for a dialog while Android may pause us. */
    private final Object lock = new Object();
    private boolean resumed;
    /** The dialog BAE's thread waits for. */
    private Waiting waiting;

    static native void nativeInput(int kind, String text);
    static native void nativeIme(int height);
    static native void nativeLocaleChanged();

    static String systemLocale() {
        BaeActivity activity = current;
        if (activity != null) {
            android.os.LocaleList locales = activity.getResources().getConfiguration().getLocales();
            if (!locales.isEmpty()) {
                return locales.get(0).toLanguageTag();
            }
        }
        return java.util.Locale.getDefault().toLanguageTag();
    }

    @Override
    public void onConfigurationChanged(android.content.res.Configuration config) {
        super.onConfigurationChanged(config);
        nativeLocaleChanged();
    }

    /** A dialog another thread waits for. */
    static final class Waiting {
        final CountDownLatch done = new CountDownLatch(1);
        volatile String result;
        AlertDialog dialog;

        void finish(String value) {
            if (done.getCount() > 0) {
                result = value;
                done.countDown();
            }
        }
    }

    /** Makes the dialog on the UI thread; it calls {@link Waiting#finish} when it closes. */
    interface Opener {
        AlertDialog open(BaeActivity activity, Waiting waiting);
    }

    @Override
    protected void onCreate(Bundle state) {
        Diagnostics.install(this);
        // NativeActivity loads the library too, but not so that Java finds nativeInput in it.
        // Do not load it in a class initializer: recovery must work without this library.
        System.loadLibrary("bae_android");
        // Before super: it starts BAE's thread, which asks for libraryDir().
        current = this;
        super.onCreate(state);
        keyboard = new KeyboardView(this);
        keyboard.setOnApplyWindowInsetsListener((view, insets) -> {
            int bottom = insets.getInsets(WindowInsets.Type.ime()).bottom;
            int height = Math.round(bottom / getResources().getDisplayMetrics().density);
            if (height != imeHeight) {
                imeHeight = height;
                nativeIme(height);
            }
            return insets;
        });
        addContentView(keyboard, new ViewGroup.LayoutParams(1, 1));
        keyboard.requestApplyInsets();
        askForFiles();
    }

    @Override
    public void onBackPressed() {
        if (imeHeight > 0) {
            showKeyboard(false);
        } else {
            nativeInput(4, "");
        }
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) {
            WindowInsetsController bars = getWindow().getInsetsController();
            if (bars != null) {
                bars.setSystemBarsBehavior(
                        WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                bars.hide(WindowInsets.Type.systemBars());
            }
        }
    }

    @Override
    protected void onPause() {
        // super waits for BAE's thread, which must not be waiting for a dialog here (nor for
        // one that was asked for and is not shown yet).
        Waiting open;
        synchronized (lock) {
            resumed = false;
            open = waiting;
            waiting = null;
        }
        if (open != null) {
            open.finish(null);
            if (open.dialog != null) {
                open.dialog.dismiss();
            }
        }
        super.onPause();
    }

    @Override
    protected void onDestroy() {
        // super would wait for BAE's thread to end, and winit does not hear of this.
        android.os.Process.killProcess(android.os.Process.myPid());
    }

    private void askForFiles() {
        if (Environment.isExternalStorageManager()) {
            return;
        }
        new AlertDialog.Builder(this)
                .setTitle(R.string.files_title)
                .setMessage(R.string.files_message)
                .setPositiveButton(R.string.files_allow, (d, w) -> {
                    Uri app = Uri.parse("package:" + getPackageName());
                    try {
                        startActivity(new Intent(
                                Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, app));
                    } catch (android.content.ActivityNotFoundException e) {
                        startActivity(new Intent(
                                Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION));
                    }
                })
                .setNegativeButton(android.R.string.cancel, null)
                .show();
    }

    private static String ask(Opener opener) {
        BaeActivity activity = current;
        if (activity == null) {
            return null;
        }
        Waiting waiting = new Waiting();
        synchronized (activity.lock) {
            if (!activity.resumed || activity.waiting != null) {
                return null;
            }
            activity.waiting = waiting;
        }
        activity.runOnUiThread(() -> {
            if (waiting.done.getCount() == 0) {
                return;
            }
            waiting.dialog = opener.open(activity, waiting);
            waiting.dialog.setOnDismissListener(d -> waiting.finish(null));
        });
        try {
            waiting.done.await();
        } catch (InterruptedException e) {
            return null;
        } finally {
            synchronized (activity.lock) {
                if (activity.waiting == waiting) {
                    activity.waiting = null;
                }
            }
        }
        return waiting.result;
    }

    @Override
    protected void onResume() {
        super.onResume();
        synchronized (lock) {
            resumed = true;
        }
    }

    /** Paths separated by line feeds; null when cancelled. */
    static String pick(int mode, String title, String extensions, String folder, String name) {
        return ask((activity, waiting) ->
                new FileBrowser(activity, waiting, mode, title, extensions, folder, name).open());
    }

    static void message(String title, String body) {
        ask((activity, waiting) -> new AlertDialog.Builder(activity)
                .setTitle(title)
                .setMessage(body)
                .setPositiveButton(android.R.string.ok, null)
                .show());
    }

    static String libraryDir() {
        BaeActivity activity = current;
        return activity == null ? null : activity.getApplicationInfo().nativeLibraryDir;
    }

    static void shareDiagnostics() {
        BaeActivity activity = current;
        if (activity != null) {
            activity.runOnUiThread(() -> Diagnostics.share(activity));
        }
    }

    static String clipboardText() {
        BaeActivity activity = current;
        if (activity == null) {
            return null;
        }
        ClipboardManager clipboard = activity.getSystemService(ClipboardManager.class);
        ClipData clip = clipboard.getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) {
            return null;
        }
        CharSequence text = clip.getItemAt(0).coerceToText(activity);
        return text == null ? null : text.toString();
    }

    static void setClipboardText(String text) {
        BaeActivity activity = current;
        if (activity != null) {
            activity.getSystemService(ClipboardManager.class)
                    .setPrimaryClip(ClipData.newPlainText("BAE", text));
        }
    }

    static void showKeyboard(boolean show) {
        BaeActivity activity = current;
        if (activity == null) {
            return;
        }
        activity.runOnUiThread(() -> {
            InputMethodManager input = activity.getSystemService(InputMethodManager.class);
            KeyboardView view = activity.keyboard;
            if (view == null) {
                return;
            }
            if (show) {
                view.requestFocus();
                input.showSoftInput(view, 0);
            } else {
                input.hideSoftInputFromWindow(view.getWindowToken(), 0);
            }
        });
    }

    static void setNumericKeyboard(boolean numeric) {
        BaeActivity activity = current;
        if (activity == null) {
            return;
        }
        activity.runOnUiThread(() -> {
            if (activity.numericKeyboard == numeric) {
                return;
            }
            activity.numericKeyboard = numeric;
            View view = activity.keyboard;
            if (view != null && view.hasFocus()) {
                activity.getSystemService(InputMethodManager.class).restartInput(view);
            }
        });
    }

    /**
     * Turns the screen: 0 landscape, 1 portrait, 2 follow the system sensor. One APK
     * holds both layouts; the workspace recomputes on the resize that follows, so the
     * project, the selection and the playhead stay where they were.
     */
    static void setOrientation(int mode) {
        BaeActivity activity = current;
        if (activity == null) {
            return;
        }
        final int requested;
        switch (mode) {
            case 1:
                requested = android.content.pm.ActivityInfo.SCREEN_ORIENTATION_PORTRAIT;
                break;
            case 2:
                requested = android.content.pm.ActivityInfo.SCREEN_ORIENTATION_FULL_USER;
                break;
            default:
                requested = android.content.pm.ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE;
        }
        activity.runOnUiThread(() -> {
            if (activity.getRequestedOrientation() != requested) {
                activity.setRequestedOrientation(requested);
            }
        });
    }

    /**
     * What the on-screen keyboard types into. A NativeActivity alone hears only single keys,
     * so no Chinese could be entered. Text arrives when it is committed; the keyboard shows
     * what is being composed itself.
     */
    static final class KeyboardView extends View {
        KeyboardView(Context context) {
            super(context);
            setFocusable(true);
            setFocusableInTouchMode(true);
        }

        @Override
        public boolean onCheckIsTextEditor() {
            return true;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo info) {
            info.inputType = ((BaeActivity) getContext()).numericKeyboard
                    ? InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_FLAG_DECIMAL
                            | InputType.TYPE_NUMBER_FLAG_SIGNED
                    : InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
            info.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN
                    | EditorInfo.IME_ACTION_DONE;
            return new Connection(this);
        }
    }

    static final class Connection extends BaseInputConnection {
        private String composing = "";

        Connection(View view) {
            super(view, false);
        }

        @Override
        public boolean setComposingText(CharSequence text, int cursor) {
            composing = text.toString();
            return true;
        }

        @Override
        public boolean finishComposingText() {
            String text = composing;
            composing = "";
            if (!text.isEmpty()) {
                nativeInput(0, text);
            }
            return true;
        }

        @Override
        public boolean commitText(CharSequence text, int cursor) {
            composing = "";
            if ("\n".contentEquals(text)) {
                nativeInput(2, "");
            } else if (text.length() > 0) {
                nativeInput(0, text.toString());
            }
            return true;
        }

        @Override
        public boolean deleteSurroundingText(int before, int after) {
            for (int i = 0; i < before; i++) {
                nativeInput(1, "");
            }
            for (int i = 0; i < after; i++) {
                nativeInput(3, "");
            }
            return true;
        }

        @Override
        public boolean performEditorAction(int action) {
            nativeInput(2, "");
            return true;
        }

        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            if (event.getAction() != KeyEvent.ACTION_DOWN) {
                return true;
            }
            switch (event.getKeyCode()) {
                case KeyEvent.KEYCODE_DEL:
                    nativeInput(1, "");
                    break;
                case KeyEvent.KEYCODE_ENTER:
                    nativeInput(2, "");
                    break;
                case KeyEvent.KEYCODE_FORWARD_DEL:
                    nativeInput(3, "");
                    break;
                default:
                    int c = event.getUnicodeChar();
                    if (c > 0) {
                        nativeInput(0, new String(Character.toChars(c)));
                    }
            }
            return true;
        }
    }
}
