package dev.ffcrate;

import android.database.Cursor;
import android.database.sqlite.SQLiteCursor;
import android.database.sqlite.SQLiteDatabase;
import android.database.sqlite.SQLiteProgram;
import android.database.sqlite.SQLiteStatement;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicLong;

final class SqliteService {
    private static final AtomicLong handles = new AtomicLong(1);
    private static final ConcurrentHashMap<Long, SQLiteDatabase> databases = new ConcurrentHashMap<>();
    private static final ConcurrentHashMap<Long, Cursor> cursors = new ConcurrentHashMap<>();

    static void call(DataInputStream input, DataOutputStream output) throws IOException {
        int operation = input.readUnsignedByte();
        if (operation == 0) {
            String path = HostServices.string(input);
            SQLiteDatabase database = path.equals(":memory:") ? SQLiteDatabase.create(null)
                : SQLiteDatabase.openDatabase(path, null, SQLiteDatabase.CREATE_IF_NECESSARY);
            try {
                database.setForeignKeyConstraintsEnabled(true);
            } catch (RuntimeException error) {
                database.close();
                throw error;
            }
            long id = handles.getAndIncrement();
            databases.put(id, database);
            output.writeLong(id);
            return;
        }
        long id = input.readLong();
        if (operation == 4 || operation == 5) {
            Cursor cursor = operation == 5 ? cursors.remove(id) : cursors.get(id);
            if (cursor == null) throw new IOException("Database cursor is closed");
            if (operation == 5) cursor.close();
            else writeRow(cursor, output);
            return;
        }
        SQLiteDatabase database = operation == 10 ? databases.remove(id) : databases.get(id);
        if (database == null) throw new IOException("SQLite connection is closed");
        switch (operation) {
            case 1: {
                try (Cursor result = database.rawQuery("PRAGMA busy_timeout = " + input.readInt(), null)) {
                    result.moveToFirst();
                }
                break;
            }
            case 2: {
                String sql = HostServices.string(input);
                Object[] arguments = arguments(input);
                boolean standalone = !database.inTransaction();
                if (standalone) database.beginTransactionNonExclusive();
                try (SQLiteStatement statement = database.compileStatement(sql)) {
                    bind(statement, arguments);
                    output.writeLong(statement.executeUpdateDelete());
                    try (Cursor row = database.rawQuery("SELECT last_insert_rowid()", null)) {
                        if (!row.moveToFirst()) throw new IOException("SQLite did not return the last row ID");
                        output.writeLong(row.getLong(0));
                    }
                    if (standalone) database.setTransactionSuccessful();
                } finally {
                    if (standalone) database.endTransaction();
                }
                break;
            }
            case 3: {
                String sql = HostServices.string(input);
                Object[] args = arguments(input);
                Cursor cursor = database.rawQueryWithFactory((db, driver, table, query) -> {
                    bind(query, args);
                    return new SQLiteCursor(driver, table, query);
                }, sql, null, null);
                try {
                    String[] columns = cursor.getColumnNames();
                    long key = handles.getAndIncrement();
                    output.writeLong(key);
                    output.writeInt(columns.length);
                    for (String column : columns) HostServices.string(output, column);
                    cursors.put(key, cursor);
                } catch (RuntimeException | IOException error) {
                    cursor.close();
                    throw error;
                }
                break;
            }
            case 6: database.execSQL(HostServices.string(input)); break;
            case 7:
                if (database.inTransaction()) throw new IOException("SQLite transaction already in progress");
                database.beginTransactionNonExclusive();
                break;
            case 8:
                try { database.setTransactionSuccessful(); } finally { database.endTransaction(); }
                break;
            case 9: database.endTransaction(); break;
            case 10: database.close(); break;
            default: throw new IOException("Unknown SQLite operation");
        }
    }

    private static Object[] arguments(DataInputStream input) throws IOException {
        int count = input.readInt();
        if (count < 0 || count > 32766) throw new IOException("Invalid SQLite parameter count");
        Object[] result = new Object[count];
        for (int index = 0; index < count; index++) {
            switch (input.readUnsignedByte()) {
                case 0: result[index] = null; break;
                case 1: result[index] = input.readLong(); break;
                case 2: result[index] = input.readDouble(); break;
                case 3: result[index] = HostServices.string(input); break;
                case 4: result[index] = HostServices.bytes(input); break;
                default: throw new IOException("Unknown SQLite parameter type");
            }
        }
        return result;
    }

    private static void bind(SQLiteProgram statement, Object[] arguments) {
        for (int i = 0; i < arguments.length; i++) {
            Object value = arguments[i];
            int index = i + 1;
            if (value == null) statement.bindNull(index);
            else if (value instanceof Long) statement.bindLong(index, (Long)value);
            else if (value instanceof Double) statement.bindDouble(index, (Double)value);
            else if (value instanceof String) statement.bindString(index, (String)value);
            else statement.bindBlob(index, (byte[])value);
        }
    }

    private static void writeRow(Cursor cursor, DataOutputStream output) throws IOException {
        boolean available = cursor.moveToNext();
        output.writeBoolean(available);
        if (!available) return;
        for (int i = 0; i < cursor.getColumnCount(); i++) {
            int kind = cursor.getType(i);
            output.writeByte(kind);
            switch (kind) {
                case Cursor.FIELD_TYPE_INTEGER: output.writeLong(cursor.getLong(i)); break;
                case Cursor.FIELD_TYPE_FLOAT: output.writeDouble(cursor.getDouble(i)); break;
                case Cursor.FIELD_TYPE_STRING: HostServices.string(output, cursor.getString(i)); break;
                case Cursor.FIELD_TYPE_BLOB: HostServices.bytes(output, cursor.getBlob(i)); break;
                default: break;
            }
        }
    }
}
