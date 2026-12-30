package violet;

/** The app's screen, text and touches (screen/src/lib.rs). One thread only. */
public final class Glass {
    static { System.load("/apps/dexhello/lib/libviolet_glass.so"); }

    public static final int DOWN = 1, MOVE = 2, UP = 3, LIFECYCLE = 7;
    public static final int FOCUS_GAINED = 1, FOCUS_LOST = 2, QUIT = 3;

    /** width << 16 | height, or 0. */
    public static native int open();
    public static native void clip(int l, int t, int r, int b);
    public static native void roundRect(float l, float t, float r, float b, float radius, int color);
    public static native void circle(float x, float y, float radius, int color);
    public static native void line(float x0, float y0, float x1, float y1, float width, int color);
    public static native void text(String s, float x, float baseline, float size, int bold, int color);
    public static native int textWidth(String s, float size, int bold);
    /** ascent << 16 | descent. */
    public static native int textHeight(float size, int bold);
    public static native void show(int l, int t, int r, int b);
    /** kind, code, x, y, value into out: its time in µs, 0 if none came in time, -1 at the end. */
    public static native long event(int[] out, int millis);

    private Glass() {}
}
