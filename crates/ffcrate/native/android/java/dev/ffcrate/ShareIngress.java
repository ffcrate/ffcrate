package dev.ffcrate;

import android.content.ClipData;
import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.UUID;

final class ShareIngress {
    private static final long LIMIT = 128L * 1024 * 1024;
    private ShareIngress() {}

    static boolean accepts(Intent intent) {
        return intent != null && (Intent.ACTION_SEND.equals(intent.getAction()) || Intent.ACTION_SEND_MULTIPLE.equals(intent.getAction()));
    }

    static void receive(Context context, Intent intent) throws IOException {
        File root = new File(context.getFilesDir(), "data/ffcrate-incoming");
        if (!root.isDirectory() && !root.mkdirs()) throw new IOException("Cannot create the share inbox");
        String[] entries = root.list();
        if (entries == null || entries.length >= 64) throw new IOException("The share inbox is full");
        String id = UUID.randomUUID().toString().replace("-", "");
        File pending = new File(root, "." + id);
        File ready = new File(root, id);
        if (!pending.mkdir()) throw new IOException("Cannot stage share");
        boolean committed = false;
        try {
            ArrayList<String> fields = new ArrayList<>();
            fields.add(id);
            fields.add(text(intent.getCharSequenceExtra(Intent.EXTRA_SUBJECT)));
            String text = text(intent.getCharSequenceExtra(Intent.EXTRA_TEXT));
            fields.add(text);
            fields.add(text.startsWith("https://") && !text.matches(".*\\s.*") ? text : "");
            LinkedHashSet<Uri> uris = new LinkedHashSet<>();
            ClipData clips = intent.getClipData();
            if (clips != null) {
                for (int i = 0; i < Math.min(clips.getItemCount(), 17); ++i) {
                    Uri uri = clips.getItemAt(i).getUri();
                    if (uri != null) uris.add(uri);
                }
            }
            if (Intent.ACTION_SEND_MULTIPLE.equals(intent.getAction())) {
                ArrayList<Uri> direct = intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
                if (direct != null) uris.addAll(direct);
            } else {
                Uri direct = intent.getParcelableExtra(Intent.EXTRA_STREAM);
                if (direct != null) uris.add(direct);
            }
            if (uris.size() > 16 || (uris.isEmpty() && text.isEmpty() && fields.get(1).isEmpty())) {
                throw new IOException("Empty or oversized share");
            }
            int index = 0;
            long remaining = LIMIT;
            ContentResolver resolver = context.getContentResolver();
            for (Uri uri : uris) {
                if (uri == null || !"content".equals(uri.getScheme())) throw new IOException("Expected a shared content URI");
                String name = fileName(resolver, uri, index);
                String type = resolver.getType(uri);
                if (type == null) type = "application/octet-stream";
                boolean pdf = "application/pdf".equals(type) || name.toLowerCase(java.util.Locale.ROOT).endsWith(".pdf");
                if (pdf) {
                    type = "application/pdf";
                    if (!name.toLowerCase(java.util.Locale.ROOT).endsWith(".pdf")) name += ".pdf";
                }
                String copied = index + "-" + name;
                File destination = new File(pending, copied);
                byte[] prefix = new byte[5];
                int prefixLength = 0;
                try (InputStream input = resolver.openInputStream(uri);
                     FileOutputStream output = new FileOutputStream(destination)) {
                    if (input == null) throw new IOException("Cannot open a shared attachment");
                    byte[] buffer = new byte[65536];
                    for (int count; (count = input.read(buffer)) != -1; ) {
                        if (count > remaining) throw new IOException("Shared files exceed the inbox limit");
                        int check = Math.min(5 - prefixLength, count);
                        System.arraycopy(buffer, 0, prefix, prefixLength, check);
                        prefixLength += check;
                        output.write(buffer, 0, count);
                        remaining -= count;
                    }
                    output.getFD().sync();
                }
                if (pdf && !"%PDF-".equals(new String(prefix, StandardCharsets.US_ASCII))) {
                    throw new IOException("The shared file has no PDF header");
                }
                fields.add(name);
                fields.add(type);
                fields.add(new File(ready, copied).getAbsolutePath());
                index++;
            }
            StringBuilder packet = new StringBuilder("ready");
            for (String field : fields) {
                packet.append('\t');
                for (byte value : field.getBytes(StandardCharsets.UTF_8)) {
                    packet.append(Character.forDigit((value & 255) >> 4, 16));
                    packet.append(Character.forDigit(value & 15, 16));
                }
            }
            try (FileOutputStream output = new FileOutputStream(new File(pending, "share.packet"))) {
                output.write(packet.toString().getBytes(StandardCharsets.US_ASCII));
                output.getFD().sync();
            }
            if (!pending.renameTo(ready)) throw new IOException("Cannot commit the shared attachments");
            committed = true;
        } finally {
            if (!committed) {
                File[] files = pending.listFiles();
                if (files != null) for (File file : files) file.delete();
                pending.delete();
            }
        }
    }

    private static String text(CharSequence text) {
        return text == null ? "" : text.subSequence(0, Math.min(4096, text.length())).toString();
    }

    private static String fileName(ContentResolver resolver, Uri uri, int index) {
        try (Cursor metadata = resolver.query(uri, new String[] { OpenableColumns.DISPLAY_NAME }, null, null, null)) {
            if (metadata != null && metadata.moveToFirst() && !metadata.isNull(0)) {
                String label = metadata.getString(0).replaceAll("[/\\\\:*?\"<>|\\p{Cntrl}]", "_").trim();
                if (label.length() > 100) label = label.substring(0, 100);
                if (!label.isEmpty() && !label.startsWith(".") && !label.endsWith(".")) return label;
            }
        } catch (RuntimeException ignored) {}
        return "attachment-" + (index + 1);
    }
}
