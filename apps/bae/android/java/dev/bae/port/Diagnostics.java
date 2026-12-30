package dev.bae.port;

import android.app.Activity;
import android.content.ClipData;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.os.Process;
import android.widget.Toast;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.PrintWriter;
import java.io.RandomAccessFile;
import java.io.StringWriter;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.util.Arrays;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.regex.Pattern;

/** Only app-owned diagnostic files. Never walk the project, media or cache trees. */
final class Diagnostics {
    private static final String NATIVE = "last-native-crash.txt";
    private static final String JAVA = "last-java-crash";
    private static final Pattern LOG = Pattern.compile("bae-[0-9-]+(?:\\.[0-9]+)?\\.log");
    private static final Pattern CRASH = Pattern.compile(
            "(?:(?:java-|native-)?crash-[0-9-]+|last-native-crash)\\.txt");
    private static final Pattern PATH = Pattern.compile(
            "(?i)(?:[a-z]:[\\\\/]|(?:file|content)://|(?<![\\w.])/[^/\\s]+/|\\\\\\\\)[^\\r\\n\"]*");
    private static final AtomicBoolean SHARING = new AtomicBoolean();

    private static File logs(Context app) {
        File external = app.getExternalFilesDir(null);
        return new File(external != null ? external : app.getFilesDir(), "logs");
    }

    static boolean hasCrash(Context app) {
        try {
            File dir = new File(logs(app), "crashes");
            return new File(dir, NATIVE).isFile() || new File(dir, JAVA).isFile();
        } catch (RuntimeException ignored) {
            return false;
        }
    }

    static void archiveCrash(Context app) {
        File dir = new File(logs(app), "crashes");
        File marker = new File(dir, NATIVE);
        if (marker.isFile()) {
            marker.renameTo(new File(dir, "native-crash-" + System.currentTimeMillis() + ".txt"));
        }
        // Java already wrote a timestamped report. Do not consume bae-platform's
        // separate last-crash.txt marker: the editor needs it for project recovery.
        new File(dir, JAVA).delete();
    }

    static void install(Context context) {
        Context app = context.getApplicationContext();
        Thread.UncaughtExceptionHandler previous = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((thread, error) -> {
            try {
                File dir = new File(logs(app), "crashes");
                dir.mkdirs();
                new File(dir, JAVA).createNewFile();
                long time = System.currentTimeMillis();
                StringWriter trace = new StringWriter();
                error.printStackTrace(new PrintWriter(trace));
                String report = device(app) + "time_ms=" + time + "\nthread=" + thread.getName()
                        + "\n" + trace;
                File file = new File(dir, "java-crash-" + time + ".txt");
                try (FileOutputStream out = new FileOutputStream(file)) {
                    out.write(redact(report).getBytes(StandardCharsets.UTF_8));
                    out.flush();
                    out.getFD().sync();
                }
            } catch (Throwable ignored) {
                // Low memory or unwritable storage must not hide the original exception.
            } finally {
                if (previous != null) {
                    previous.uncaughtException(thread, error);
                } else {
                    Process.killProcess(Process.myPid());
                }
            }
        });
        // Keep the failed run's build and device even if the next launch is after an update.
        try {
            File dir = logs(app);
            dir.mkdirs();
            try (FileOutputStream out = new FileOutputStream(new File(dir, "android-startup.txt"))) {
                out.write((device(app) + "time_ms=" + System.currentTimeMillis() + "\npid="
                        + Process.myPid() + "\n").getBytes(StandardCharsets.UTF_8));
            }
        } catch (IOException | RuntimeException ignored) {
            // Diagnostics are optional; startup is not.
        }
    }

    private static String device(Context app) {
        String version = "unknown";
        try {
            PackageInfo info = app.getPackageManager().getPackageInfo(app.getPackageName(), 0);
            version = info.versionName + " (" + info.getLongVersionCode() + ")";
        } catch (PackageManager.NameNotFoundException | RuntimeException ignored) {
        }
        String soc = Build.VERSION.SDK_INT >= 31
                ? Build.SOC_MANUFACTURER + " " + Build.SOC_MODEL : Build.HARDWARE;
        return "BAE " + version + "\nAndroid " + Build.VERSION.RELEASE + " (API " + Build.VERSION.SDK_INT
                + ") build=" + Build.ID + " patch=" + Build.VERSION.SECURITY_PATCH
                + "\ndevice=" + Build.MANUFACTURER + " " + Build.MODEL + " (" + Build.DEVICE + ")"
                + "\nhardware=" + Build.HARDWARE + " board=" + Build.BOARD + " soc=" + soc
                + "\nABIs=" + String.join(", ", Build.SUPPORTED_ABIS) + "\n";
    }

    private static String redact(String text) {
        return PATH.matcher(text).replaceAll("[path]");
    }

    // Retain both the adapter at startup and the latest operations. A single session
    // log can be 64 MiB; bound reads, memory and the resulting share, even on failure.
    private static String excerpt(File file) throws IOException {
        try (RandomAccessFile in = new RandomAccessFile(file, "r")) {
            long size = in.length();
            byte[] data = new byte[(int) Math.min(size, 192 * 1024)];
            if (size == data.length) {
                in.readFully(data);
                return redact(new String(data, StandardCharsets.UTF_8));
            }
            int head = 64 * 1024;
            in.readFully(data, 0, head);
            in.seek(size - (data.length - head));
            in.readFully(data, head, data.length - head);
            String tail = new String(data, head, data.length - head, StandardCharsets.UTF_8);
            int nextLine = tail.indexOf('\n');
            return redact(new String(data, 0, head, StandardCharsets.UTF_8))
                    + "\n[... truncated ...]\n" + (nextLine < 0 ? "" : redact(tail.substring(nextLine + 1)));
        }
    }

    private static void collect(Map<String, String> reports, File dir, String prefix,
            Pattern names, int limit) {
        if (!Files.isDirectory(dir.toPath(), LinkOption.NOFOLLOW_LINKS)) {
            return;
        }
        File[] files = dir.listFiles(f -> names.matcher(f.getName()).matches()
                && Files.isRegularFile(f.toPath(), LinkOption.NOFOLLOW_LINKS));
        if (files == null) {
            return;
        }
        Arrays.sort(files, Comparator.comparingLong(File::lastModified).reversed());
        for (int i = 0; i < Math.min(files.length, limit); i++) {
            try {
                reports.put(prefix + files[i].getName(), excerpt(files[i]));
            } catch (IOException ignored) {
                // Logs can rotate during a share.
            }
        }
    }

    /** Both callers are on the UI thread. Only launch the chooser there, not the zip work. */
    static void share(Activity activity) {
        if (!SHARING.compareAndSet(false, true)) {
            return;
        }
        new Thread(() -> {
            Context app = activity.getApplicationContext();
            Map<String, String> reports = new LinkedHashMap<>();
            String device = device(app);
            reports.put("device.txt", device);
            try {
                File dir = logs(app);
                if (Files.isDirectory(dir.toPath(), LinkOption.NOFOLLOW_LINKS)) {
                    collect(reports, new File(dir, "crashes"), "crashes/", CRASH, 6);
                    collect(reports, dir, "logs/", LOG, 4);
                }
                if (reports.size() == 1) {
                    reports.put("device.txt", device + app.getString(R.string.diagnostics_empty));
                }
                collect(reports, dir, "logs/", Pattern.compile("android-startup\\.txt"), 1);
                Uri uri = DiagnosticsProvider.create(app, reports);
                if (DiagnosticsProvider.MIME.equals(app.getContentResolver().getType(uri))) {
                    activity.runOnUiThread(() -> send(activity, reports, uri));
                    return;
                }
            } catch (IOException | RuntimeException ignored) {
                // Storage or the provider can be unavailable. Still share plain text.
            }
            activity.runOnUiThread(() -> send(activity, reports, null));
        }, "BAE diagnostics").start();
    }

    private static void send(Activity activity, Map<String, String> reports, Uri uri) {
        SHARING.set(false);
        if (activity.isFinishing() || activity.isDestroyed()) {
            return;
        }
        String title = activity.getString(R.string.share_diagnostics);
        if (uri != null) {
            Intent send = new Intent(Intent.ACTION_SEND).setType(DiagnosticsProvider.MIME)
                    .putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            send.setClipData(ClipData.newRawUri(title, uri));
            try {
                activity.startActivity(Intent.createChooser(send, title));
                return;
            } catch (RuntimeException ignored) {
                // Some devices reject grants to third-party share targets.
            }
        }
        // Stay well below the Binder transaction limit; reserve space for each file.
        StringBuilder text = new StringBuilder();
        for (Map.Entry<String, String> entry : reports.entrySet()) {
            String value = entry.getValue();
            text.append("\n--- ").append(entry.getKey()).append(" ---\n");
            if (value.length() > 6000) {
                text.append(value, 0, 3000).append("\n...\n").append(value.substring(value.length() - 3000));
            } else {
                text.append(value);
            }
        }
        try {
            Intent send = new Intent(Intent.ACTION_SEND).setType("text/plain")
                    .putExtra(Intent.EXTRA_TEXT, text.toString());
            activity.startActivity(Intent.createChooser(send, title));
        } catch (RuntimeException ignored) {
            Toast.makeText(activity, R.string.diagnostics_unavailable, Toast.LENGTH_LONG).show();
        }
    }
}
