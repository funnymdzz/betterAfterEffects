package dev.bae.port;

import android.app.Activity;
import android.app.AlertDialog;
import android.app.AppComponentFactory;
import android.app.Application;
import android.content.Intent;
import android.os.Bundle;

/** A regular Activity, before NativeActivity.onCreate could start the crashing driver again. */
public final class RecoveryActivity extends Activity {
    /** Keep the launcher's component (and singleTask behavior) even on a recovery launch. */
    public static final class Factory extends AppComponentFactory {
        private Application app;
        private static boolean continuing;

        @Override
        public Application instantiateApplication(ClassLoader loader, String name)
                throws InstantiationException, IllegalAccessException, ClassNotFoundException {
            app = super.instantiateApplication(loader, name);
            return app;
        }

        @Override
        public Activity instantiateActivity(ClassLoader loader, String name, Intent intent)
                throws InstantiationException, IllegalAccessException, ClassNotFoundException {
            if (BaeActivity.class.getName().equals(name) && app != null) {
                if (!continuing && Diagnostics.hasCrash(app)) {
                    return new RecoveryActivity();
                }
                continuing = false;
            }
            return super.instantiateActivity(loader, name, intent);
        }
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        AlertDialog dialog = new AlertDialog.Builder(this)
                .setTitle(R.string.crash_title)
                .setMessage(R.string.crash_message)
                .setPositiveButton(R.string.share_diagnostics, null)
                .setNegativeButton(R.string.crash_continue, (d, w) -> {
                    Diagnostics.archiveCrash(this);
                    // Recreate the same launcher component rather than sending a new intent
                    // to this singleTask instance. Allow continuing even on read-only storage.
                    Factory.continuing = true;
                    recreate();
                })
                .setNeutralButton(R.string.crash_close, (d, w) -> close())
                .setOnCancelListener(d -> close())
                .show();
        // Keep the dialog behind the chooser: returning must not automatically start Vulkan.
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v -> {
            Diagnostics.archiveCrash(this);
            Diagnostics.share(this);
        });
    }

    private void close() {
        Diagnostics.archiveCrash(this);
        finishAndRemoveTask();
    }
}
