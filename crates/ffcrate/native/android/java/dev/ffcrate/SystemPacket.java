package dev.ffcrate;

import java.nio.charset.StandardCharsets;

final class SystemPacket {
    private static final int LIMIT = 256 * 1024;
    private static final char[] HEX = "0123456789abcdef".toCharArray();

    private SystemPacket() {}

    static String[] read(String packet) {
        if (packet.length() > LIMIT) throw new IllegalArgumentException("System command exceeds its size limit");
        String[] parts = packet.split("\t", -1);
        for (int i = 1; i < parts.length; i++) {
            String field = parts[i];
            if (field.length() % 2 != 0) throw new IllegalArgumentException("Invalid system field");
            byte[] data = new byte[field.length() / 2];
            for (int j = 0; j < data.length; j++) {
                int high = Character.digit(field.charAt(j * 2), 16);
                int low = Character.digit(field.charAt(j * 2 + 1), 16);
                if (high < 0 || low < 0) throw new IllegalArgumentException("Invalid system field");
                data[j] = (byte)((high << 4) | low);
            }
            parts[i] = new String(data, StandardCharsets.UTF_8);
        }
        return parts;
    }

    static String send(String status, String... fields) {
        StringBuilder packet = new StringBuilder(status);
        for (String field : fields) {
            packet.append('\t');
            for (byte value : field.getBytes(StandardCharsets.UTF_8)) {
                packet.append(HEX[(value & 255) >>> 4]).append(HEX[value & 15]);
            }
        }
        if (packet.length() > LIMIT) return send("failed", "System result exceeds its size limit");
        return packet.toString();
    }
}
