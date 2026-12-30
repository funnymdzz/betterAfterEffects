package dev.bae.port;

import android.app.AlertDialog;
import android.content.Context;
import android.os.Environment;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ArrayAdapter;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.TextView;

import java.io.File;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;

/** Chooses files by their real paths, which BAE's projects refer to. */
final class FileBrowser {
    /** The modes of `Pick` in crates/bae-android-host. */
    private static final int FILE = 0;
    private static final int FILES = 1;
    private static final int FOLDER = 2;
    private static final int SAVE = 3;

    /** Where the last dialog was left. */
    private static File last;

    private final BaeActivity activity;
    private final BaeActivity.Waiting waiting;
    private final int mode;
    private final String title;
    private final Set<String> extensions = new LinkedHashSet<>();
    private final String name;
    private final Set<File> chosen = new LinkedHashSet<>();
    private final List<File> shown = new ArrayList<>();
    private File folder;
    private AlertDialog dialog;
    private TextView path;
    private EditText field;
    private ArrayAdapter<String> rows;

    FileBrowser(BaeActivity activity, BaeActivity.Waiting waiting, int mode, String title,
            String extensions, String folder, String name) {
        this.activity = activity;
        this.waiting = waiting;
        this.mode = mode;
        this.title = title;
        this.name = name;
        for (String e : extensions.split(",")) {
            if (!e.isEmpty()) {
                this.extensions.add(e.toLowerCase(Locale.ROOT));
            }
        }
        File start = folder.isEmpty() ? last : new File(folder);
        this.folder = start != null && start.isDirectory() && start.canRead()
                ? start : Environment.getExternalStorageDirectory();
    }

    AlertDialog open() {
        Context context = activity;
        int pad = (int) (12 * context.getResources().getDisplayMetrics().density);
        LinearLayout body = new LinearLayout(context);
        body.setOrientation(LinearLayout.VERTICAL);
        body.setPadding(pad, pad, pad, 0);
        path = new TextView(context);
        // Keep the file list usable in narrow portrait dialogs and after rotation.
        path.setMaxLines(1);
        path.setEllipsize(android.text.TextUtils.TruncateAt.MIDDLE);
        body.addView(path);
        ListView list = new ListView(context);
        rows = new ArrayAdapter<>(context, android.R.layout.simple_list_item_1);
        list.setAdapter(rows);
        list.setOnItemClickListener((parent, view, at, id) -> tapped(shown.get(at)));
        body.addView(list, new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        if (mode == SAVE) {
            field = new EditText(context);
            field.setSingleLine(true);
            field.setText(name);
            body.addView(field);
        }
        AlertDialog.Builder builder = new AlertDialog.Builder(context)
                .setTitle(title)
                .setView(body)
                .setNegativeButton(android.R.string.cancel, null);
        if (mode != FILE) {
            builder.setPositiveButton(android.R.string.ok, null);
        }
        if (mode == SAVE || mode == FOLDER) {
            builder.setNeutralButton(R.string.new_folder, null);
        }
        dialog = builder.show();
        // Set here and not in the builder: these must not close the dialog by themselves.
        View ok = dialog.getButton(AlertDialog.BUTTON_POSITIVE);
        if (ok != null) {
            ok.setOnClickListener(v -> accept());
        }
        View create = dialog.getButton(AlertDialog.BUTTON_NEUTRAL);
        if (create != null) {
            create.setOnClickListener(v -> newFolder());
        }
        list();
        return dialog;
    }

    private void list() {
        last = folder;
        path.setText(folder.getPath());
        shown.clear();
        rows.clear();
        File up = folder.getParentFile();
        if (up != null && up.canRead()) {
            shown.add(up);
            rows.add("↑ ..");
        }
        File[] files = folder.listFiles();
        if (files == null) {
            files = new File[0];
        }
        Arrays.sort(files, (a, b) -> a.isDirectory() != b.isDirectory()
                ? (a.isDirectory() ? -1 : 1)
                : a.getName().compareToIgnoreCase(b.getName()));
        for (File file : files) {
            if (file.isHidden() || (!file.isDirectory() && !fits(file))) {
                continue;
            }
            shown.add(file);
            rows.add(file.isDirectory() ? "📁 " + file.getName()
                    : (chosen.contains(file) ? "☑ " : mode == FILES ? "☐ " : "") + file.getName());
        }
    }

    private boolean fits(File file) {
        if (mode == FOLDER) {
            return false;
        }
        String name = file.getName();
        String extension = name.substring(name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT);
        return extensions.isEmpty() || extensions.contains(extension);
    }

    private void tapped(File file) {
        if (file.isDirectory()) {
            folder = file;
            list();
        } else if (mode == FILE) {
            finish(file.getPath());
        } else if (mode == SAVE) {
            field.setText(file.getName());
        } else {
            if (!chosen.remove(file)) {
                chosen.add(file);
            }
            list();
        }
    }

    private void accept() {
        if (mode == FOLDER) {
            finish(folder.getPath());
        } else if (mode == SAVE) {
            String typed = field.getText().toString().trim();
            if (!typed.isEmpty() && !typed.contains("/")) {
                finish(new File(folder, typed).getPath());
            }
        } else if (!chosen.isEmpty()) {
            StringBuilder paths = new StringBuilder();
            for (File file : chosen) {
                paths.append(paths.length() == 0 ? "" : "\n").append(file.getPath());
            }
            finish(paths.toString());
        }
    }

    private void newFolder() {
        EditText typed = new EditText(activity);
        typed.setSingleLine(true);
        new AlertDialog.Builder(activity)
                .setTitle(R.string.new_folder)
                .setView(typed)
                .setNegativeButton(android.R.string.cancel, null)
                .setPositiveButton(android.R.string.ok, (d, w) -> {
                    File made = new File(folder, typed.getText().toString().trim());
                    if (made.isDirectory() || made.mkdir()) {
                        folder = made;
                        list();
                    }
                })
                .show();
    }

    private void finish(String result) {
        waiting.finish(result);
        dialog.dismiss();
    }
}
