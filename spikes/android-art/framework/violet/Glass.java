package violet;

/** The app's screen, text and touches (screen/src/lib.rs). One thread only. */
public final class Glass {
    static { System.load(System.getenv("DEX_HOME") + "/lib/libviolet_glass.so"); }

    public static final int DOWN = 1, MOVE = 2, UP = 3, KEY_DOWN = 4, LIFECYCLE = 7, TEXT = 8;
    public static final int FOCUS_GAINED = 1, FOCUS_LOST = 2, QUIT = 3;

    /** width << 16 | height, or 0. */
    public static native int open();
    public static native void clip(int l, int t, int r, int b);
    public static native void roundRect(float l, float t, float r, float b, float radius, int color);
    public static native void circle(float x, float y, float radius, int color);
    public static native void line(float x0, float y0, float x1, float y1, float width, int color);
    /** face: 0 regular, 1 bold, 2 monospaced. */
    public static native void text(String s, float x, float baseline, float size, int face, int color);
    public static native int textWidth(String s, float size, int face);
    /** ascent << 16 | descent. */
    public static native int textHeight(float size, int face);
    public static native void show(int l, int t, int r, int b);
    // The phone's keyboard, drawn over the window's foot.
    /** Raise it, its last key saying `action`; or lower it, with null. */
    public static native void keys(String action);
    /** Where its top edge is when it is up. */
    public static native int keysTop();
    /** One frame of its way: 1 it is in sight, 2 it is moving. */
    public static native int keysStep();
    public static native void keysDraw();
    /** How long until it has something to do by itself, in ms; -1: nothing. */
    public static native int keysWait();
    /** An event (or kind 0, for its own time) and the text of the field: the text it is now, null if that is the same.
     *  io[0] is the caret, both ways; into io[1] come 1 if the last key was touched, 2 if it is to be drawn again. */
    public static native String keysTyped(int kind, int code, int x, int y, int value, String text, int[] io);
    /** kind, code, x, y, value into out: its time in µs, 0 if none came in time, -1 at the end. */
    public static native long event(int[] out, int millis);

    private Glass() {}
}
