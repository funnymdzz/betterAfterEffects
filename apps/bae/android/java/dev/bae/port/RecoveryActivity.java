package dev.bae.port;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.os.Bundle;

/** A regular Activity, before NativeActivity.onCreate could start the crashing driver again. */
public final class RecoveryActivity extends Activity {
    private void startEditor() {
        // Recreating this Java window as a NativeActivity can deliver a null InputQueue
        // from ViewRootImpl.notifyChildRebuilt. Start a separate component instead.
        startActivity(new Intent(this, BaeActivity.class));
        finish();
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        if (!Diagnostics.hasCrash(this)) {
            startEditor();
            return;
        }
        AlertDialog dialog = new AlertDialog.Builder(this)
                .setTitle(R.string.crash_title)
                .setMessage(R.string.crash_message)
                .setPositiveButton(R.string.share_diagnostics, null)
                .setNegativeButton(R.string.crash_continue, (d, w) -> {
                    Diagnostics.archiveCrash(this);
                    startEditor();
                })
                .setNeutralButton(R.string.crash_close, (d, w) -> close())
                .setOnCancelListener(d -> close())
                .show();
        // Keep the dialog behind the chooser: returning must not automatically start Vulkan.
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(v -> {
            Diagnostics.share(this);
        });
    }

    private void close() {
        Diagnostics.archiveCrash(this);
        finishAndRemoveTask();
    }
}
