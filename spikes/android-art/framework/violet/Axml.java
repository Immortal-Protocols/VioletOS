package violet;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.util.HashSet;
import java.util.Set;

/** Android's compiled XML, read tag by tag; the one it stands at is the AttributeSet views are made from. */
public final class Axml implements android.util.AttributeSet {
    public static final int START = 1, END = 2, DONE = 3;
    static final int REFERENCE = 1, ATTRIBUTE = 2, STRING = 3, FLOAT = 4, DIMENSION = 5, FIRST_INT = 0x10, BOOLEAN = 0x12, FIRST_COLOR = 0x1c, LAST_COLOR = 0x1f;

    private final ByteBuffer b;
    private final Apk apk;
    private final String[] strings;
    private int[] ids = {};
    private int at, tag = -1;
    private final Set<Integer> used = new HashSet<>();

    Axml(byte[] file, Apk apk) {
        this.apk = apk;
        b = ByteBuffer.wrap(file).order(ByteOrder.LITTLE_ENDIAN);
        if (u16(b, 0) != 3) throw new IllegalArgumentException("not compiled XML");
        at = u16(b, 2);
        strings = strings(b, at);
        at += b.getInt(at + 4);
    }

    static int u16(ByteBuffer b, int at) { return b.getShort(at) & 0xffff; }

    /** A string pool (ResStringPool): UTF-8 or UTF-16. */
    static String[] strings(ByteBuffer b, int at) {
        if (u16(b, at) != 1) throw new IllegalArgumentException("no string pool");
        String[] all = new String[b.getInt(at + 8)];
        boolean utf8 = (b.getInt(at + 16) & 256) != 0;
        int index = at + u16(b, at + 2), data = at + b.getInt(at + 20);
        for (int i = 0; i < all.length; i++) {
            int p = data + b.getInt(index + 4 * i), n;
            if (utf8) {
                p += b.get(p) < 0 ? 2 : 1; // its length in UTF-16
                n = b.get(p++);
                if (n < 0) n = (n & 127) << 8 | b.get(p++) & 255;
            } else {
                n = u16(b, p);
                p += 2;
                if (n > 0x7fff) { n = (n & 0x7fff) << 16 | u16(b, p); p += 2; }
                n *= 2;
            }
            all[i] = new String(b.array(), p, n, utf8 ? StandardCharsets.UTF_8 : StandardCharsets.UTF_16LE);
        }
        return all;
    }

    /** The next start or end of a tag, or DONE. */
    int next() {
        tag = -1;
        while (at < b.capacity()) {
            int kind = u16(b, at), here = at;
            at += b.getInt(at + 4);
            if (kind == 0x180) {
                ids = new int[(b.getInt(here + 4) - 8) / 4];
                for (int i = 0; i < ids.length; i++) ids[i] = b.getInt(here + 8 + 4 * i);
            } else if (kind == 0x102) {
                tag = here + u16(b, here + 2);
                used.clear();
                return START;
            } else if (kind == 0x103) return END;
        }
        return DONE;
    }

    String name() { return strings[b.getInt(tag + 4)]; }

    private int attribute(int i) { return tag + u16(b, tag + 8) + i * u16(b, tag + 10); }
    @Override public int getAttributeCount() { return u16(b, tag + 12); }
    @Override public String getAttributeName(int i) { return strings[b.getInt(attribute(i) + 4)]; }
    int id(int i) { int n = b.getInt(attribute(i) + 4); return n < ids.length ? ids[n] : 0; }

    /** Where its value is, following references into the resources; null when it is not given. */
    private Apk.Value value(int id, String name) {
        for (int i = 0; i < getAttributeCount(); i++) {
            if (id != 0 ? id(i) != id : !getAttributeName(i).equals(name)) continue;
            used.add(i);
            int p = attribute(i) + 15;
            Apk.Value v = new Apk.Value(b.get(p) & 255, b.getInt(p + 1), strings);
            return v.type == REFERENCE ? apk.resolve(v) : v;
        }
        return null;
    }
    public boolean has(int id) { return value(id, null) != null; }
    public String string(int id, String name) { Apk.Value v = value(id, name); return v == null ? null : v.text(); }
    public String string(int id) { return string(id, null); }
    public int integer(int id, int none) {
        Apk.Value v = value(id, null);
        return v == null ? none : v.type >= FIRST_INT && v.type <= LAST_COLOR ? v.data : unread(id, v, none);
    }
    public boolean bool(int id, boolean none) { return integer(id, none ? 1 : 0) != 0; }
    /** A length in pixels; MATCH_PARENT and WRAP_CONTENT are whole numbers and stay as they are. */
    public float length(int id, float none) {
        Apk.Value v = value(id, null);
        return v == null ? none : v.type == DIMENSION ? Apk.pixels(v.data) : v.type == FIRST_INT ? v.data : unread(id, v, (int) none);
    }
    public float number(int id, float none) {
        Apk.Value v = value(id, null);
        return v == null ? none : v.type == FLOAT ? Float.intBitsToFloat(v.data) : v.data;
    }
    /** The resource it names, not what is in it. */
    public int resource(int id) {
        for (int i = 0; i < getAttributeCount(); i++)
            if (id(i) == id && (b.get(attribute(i) + 15) & 255) == REFERENCE) { used.add(i); return b.getInt(attribute(i) + 16); }
        return 0;
    }
    private static int unread(int id, Apk.Value v, int none) {
        Apk.missing("a value of kind " + v.type + " for attribute 0x" + Integer.toHexString(id));
        return none;
    }
    /** Says which attributes of this tag nothing has asked for. */
    void leftOver() {
        for (int i = 0; i < getAttributeCount(); i++) if (!used.contains(i)) Apk.missing(name() + " android:" + getAttributeName(i));
    }
}
