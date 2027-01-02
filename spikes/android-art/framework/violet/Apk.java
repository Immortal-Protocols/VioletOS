package violet;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.HashMap;
import java.util.LinkedHashSet;
import java.util.Map;
import java.util.Set;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/** An installed APK: its manifest, and its resources as this screen and language want them. */
public final class Apk {
    /** The screen has 720 pixels across; as 360 dp that is an ordinary phone. */
    public static final float DENSITY = 2;
    private static final int DPI = (int) (160 * DENSITY), SDK = 36, WIDTH = 360, HEIGHT = 764;
    /** The one that runs here. */
    public static Apk current;
    private static final Set<String> missing = new LinkedHashSet<>();

    /** What the app asked for and this framework does not do: said once, in the log. */
    public static void missing(String what) { if (missing.add(what)) System.out.println("apk: not supported: " + what); }

    static final class Value {
        final int type, data;
        final String[] pool;
        Value(int type, int data, String[] pool) { this.type = type; this.data = data; this.pool = pool; }
        String text() {
            switch (type) {
                case Axml.STRING: return pool[data];
                case Axml.BOOLEAN: return data != 0 ? "true" : "false";
                case Axml.FLOAT: return Float.toString(Float.intBitsToFloat(data));
                default: return type >= Axml.FIRST_COLOR && type <= Axml.LAST_COLOR ? String.format("#%08x", data) : Integer.toString(data);
            }
        }
    }

    private final ZipFile zip;
    private final Map<Integer, Value> values = new HashMap<>();
    private final Map<Integer, Integer> fit = new HashMap<>(); // how far each one's density is from this screen's
    private String name, label, launcher;

    public Apk(String path) throws IOException {
        zip = new ZipFile(path);
        if (zip.getEntry("resources.arsc") != null) table(ByteBuffer.wrap(file("resources.arsc")).order(ByteOrder.LITTLE_ENDIAN));
        manifest();
    }

    public String packageName() { return name; }
    public String label() { return label == null ? name : label; }
    /** The class of the activity Home would open. */
    public String launcher() { return launcher; }

    byte[] file(String name) throws IOException {
        ZipEntry e = zip.getEntry(name);
        if (e == null) throw new IOException("the APK has no " + name);
        try (InputStream in = zip.getInputStream(e)) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] part = new byte[8192];
            for (int n; (n = in.read(part)) > 0;) out.write(part, 0, n);
            return out.toByteArray();
        }
    }

    private void manifest() throws IOException {
        Axml x = new Axml(file("AndroidManifest.xml"), this);
        String activity = null;
        boolean main = false, home = false;
        for (int e; (e = x.next()) != Axml.DONE;) {
            if (e != Axml.START) continue;
            String n = x.string(0x01010003); // android:name
            switch (x.name()) {
                case "manifest": name = x.string(0, "package"); break;
                case "application":
                    label = x.string(0x01010001);
                    if (n != null) missing("an Application class of the app's own, " + n);
                    break;
                case "activity": activity = n; main = home = false; break;
                case "activity-alias": activity = x.string(0x01010202); main = home = false; break;
                case "intent-filter": main = home = false; break;
                case "action": main |= "android.intent.action.MAIN".equals(n); break;
                case "category": home |= "android.intent.category.LAUNCHER".equals(n); break;
                default: break;
            }
            if (main && home && launcher == null) launcher = activity.startsWith(".") ? name + activity : activity.indexOf('.') < 0 ? name + "." + activity : activity;
        }
    }

    public Axml xml(int id) {
        try {
            return new Axml(file(get(id).text()), this);
        } catch (IOException e) {
            throw new IllegalArgumentException("resource 0x" + Integer.toHexString(id), e);
        }
    }
    public String string(int id) { return get(id).text(); }

    private Value get(int id) {
        Value v = resolve(new Value(Axml.REFERENCE, id, null));
        if (v == null) throw new IllegalArgumentException("no resource 0x" + Integer.toHexString(id));
        return v;
    }
    Value resolve(Value v) {
        for (int i = 0; v != null && v.type == Axml.REFERENCE && i < 20; i++) {
            if (v.data >>> 24 == 1) { missing("Android's own resource 0x" + Integer.toHexString(v.data)); return null; }
            v = values.get(v.data);
        }
        return v;
    }

    /** A length as aapt packs it (TypedValue.complexToDimension), in pixels. */
    static float pixels(int packed) {
        float n = (packed >> 8) * new float[] {1, 1f / (1 << 7), 1f / (1 << 15), 1f / (1 << 23)}[packed >> 4 & 3];
        switch (packed & 15) {
            case 0: return n;
            case 1: case 2: return n * DENSITY; // dp, and sp with text at its ordinary size
            case 3: return n * DPI / 72;
            case 4: return n * DPI;
            default: return n * DPI / 25.4f;
        }
    }

    // resources.arsc (ResourceTypes.h in AOSP)
    private void table(ByteBuffer b) {
        int at = Axml.u16(b, 2);
        String[] pool = Axml.strings(b, at);
        for (at += b.getInt(at + 4); at < b.capacity(); at += b.getInt(at + 4)) {
            if (Axml.u16(b, at) != 0x200) continue;
            int end = at + b.getInt(at + 4), pack = b.getInt(at + 8) << 24;
            for (int c = at + Axml.u16(b, at + 2); c < end; c += b.getInt(c + 4))
                if (Axml.u16(b, c) == 0x201) type(b, c, pack, pool);
        }
    }
    private void type(ByteBuffer b, int c, int pack, String[] pool) {
        int off = density(b, c + 20);
        if (off < 0) return;
        int flags = b.get(c + 9), n = b.getInt(c + 12), index = c + Axml.u16(b, c + 2), entries = c + b.getInt(c + 16);
        for (int i = 0; i < n; i++) {
            int entry = i, e;
            if ((flags & 1) != 0) { entry = Axml.u16(b, index + 4 * i); e = Axml.u16(b, index + 4 * i + 2) * 4; } // sparse
            else if ((flags & 2) != 0) { e = Axml.u16(b, index + 2 * i); if (e == 0xffff) continue; e *= 4; }
            else { e = b.getInt(index + 4 * i); if (e == -1) continue; }
            e += entries;
            int id = pack | (b.get(c + 8) & 255) << 16 | entry, kind = Axml.u16(b, e + 2);
            Integer had = fit.get(id);
            if (had != null && had <= off) continue;
            if ((kind & 1) != 0) continue; // a style, an array or a plural
            Value v = (kind & 8) != 0 ? new Value(kind >> 8, b.getInt(e + 4), pool) // compact
                : new Value(b.get(e + Axml.u16(b, e) + 3) & 255, b.getInt(e + Axml.u16(b, e) + 4), pool);
            values.put(id, v);
            fit.put(id, off);
        }
    }
    /** For a configuration (ResTable_config): -1 if it is not for this phone, else how badly it fits: 0 is best. */
    private static int density(ByteBuffer b, int at) {
        int size = b.getInt(at);
        byte[] c = new byte[64];
        for (int i = 0; i < Math.min(size, 64); i++) c[i] = b.get(at + i);
        ByteBuffer f = ByteBuffer.wrap(c).order(ByteOrder.LITTLE_ENDIAN);
        boolean english = c[8] == 'e' && c[9] == 'n';
        if (f.getInt(4) != 0 || (c[8] != 0 && !english) || (c[10] != 0 && !(c[10] == 'U' && c[11] == 'S'))) return -1;
        if (c[12] == 2 || c[12] == 3) return -1; // landscape, square
        if (Axml.u16(f, 24) > SDK || Axml.u16(f, 30) > WIDTH || Axml.u16(f, 32) > WIDTH || Axml.u16(f, 34) > HEIGHT) return -1;
        int screen = c[28] & 255, mode = c[29] & 255;
        if ((screen & 15) > 2 || (screen & 0xc0) == 0x80) return -1; // large, right to left
        if ((mode & 15) > 1 || (mode & 0x30) == 0x20) return -1; // a car, a television; night
        int dpi = Axml.u16(f, 14), off = dpi == 0 ? DPI / 2 : dpi == 0xffff || dpi == 0xfffe ? 0 : dpi >= DPI ? dpi - DPI : 2 * (DPI - dpi);
        // The more a configuration asks for, the better it fits; density decides between equals.
        int asks = (english ? 8 : 0) + (Axml.u16(f, 30) + Axml.u16(f, 32) + Axml.u16(f, 34) > 0 ? 4 : 0) + (c[12] != 0 ? 2 : 0) + (Axml.u16(f, 24) != 0 ? 1 : 0);
        return (15 - asks) << 16 | off;
    }
}
