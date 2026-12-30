package dev.bae.port;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.Map;
import java.util.UUID;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

/** Non-exported. A URI grant lets the recipient read just one immutable cache snapshot. */
public final class DiagnosticsProvider extends ContentProvider {
    static final String MIME = "application/zip";

    private static Uri uri(Context context, String name) {
        return new Uri.Builder().scheme("content").authority(context.getPackageName() + ".diagnostics")
                .appendPath(name).build();
    }

    static Uri create(Context context, Map<String, String> reports) throws IOException {
        File dir = new File(context.getCacheDir(), "diagnostics");
        dir.mkdirs();
        File[] old = dir.listFiles();
        if (old != null) {
            long cutoff = System.currentTimeMillis() - 86_400_000L;
            for (File file : old) {
                if (file.lastModified() < cutoff) {
                    file.delete();
                }
            }
        }
        File file = new File(dir, "BAE-diagnostics-" + UUID.randomUUID() + ".zip");
        try (ZipOutputStream zip = new ZipOutputStream(new FileOutputStream(file))) {
            for (Map.Entry<String, String> report : reports.entrySet()) {
                zip.putNextEntry(new ZipEntry(report.getKey()));
                zip.write(report.getValue().getBytes(StandardCharsets.UTF_8));
                zip.closeEntry();
            }
        }
        return uri(context, file.getName());
    }

    private File checkedFile(Uri uri) {
        String name = uri.getLastPathSegment();
        if (name == null || !name.matches("BAE-diagnostics-[0-9a-f-]{36}\\.zip")
                || !uri.equals(uri(getContext(), name))) {
            throw new IllegalArgumentException("Not a diagnostics URI");
        }
        return new File(new File(getContext().getCacheDir(), "diagnostics"), name);
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public String getType(Uri uri) {
        checkedFile(uri);
        return MIME;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        if (!"r".equals(mode)) {
            throw new FileNotFoundException("Read only");
        }
        return ParcelFileDescriptor.open(checkedFile(uri), ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection, String[] args, String order) {
        File file = checkedFile(uri);
        if (projection == null) {
            projection = new String[] {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
        }
        MatrixCursor result = new MatrixCursor(projection, 1);
        MatrixCursor.RowBuilder row = result.newRow();
        for (String column : projection) {
            if (OpenableColumns.DISPLAY_NAME.equals(column)) {
                row.add(file.getName());
            } else if (OpenableColumns.SIZE.equals(column)) {
                row.add(file.length());
            } else {
                row.add(null);
            }
        }
        return result;
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] args) {
        throw new UnsupportedOperationException();
    }

    @Override
    public int delete(Uri uri, String selection, String[] args) {
        throw new UnsupportedOperationException();
    }
}
