package violet;

import android.app.Activity;
import android.graphics.Canvas;
import android.view.MotionEvent;
import android.view.View;
import android.widget.EditText;

/** Runs one Activity: its life, layout, drawing, touches and typing, on the calling thread. */
public final class Host {
    private static int l, t, r, b; // what is to be drawn again; empty when r <= l
    private static boolean layout;
    private static EditText focus;
    private static boolean keys, onKeys; // the keyboard is up; the finger that is down came down on it
    /** Run once the first frame is on the screen. */
    public static Runnable shown;

    private static Activity a;
    private static View root;
    private static int w, h;
    private static boolean front;

    /** The rectangle, in the window, is out of date. */
    public static void damage(int x0, int y0, int x1, int y1) {
        if (x1 <= x0 || y1 <= y0) return;
        if (r <= l) { l = x0; t = y0; r = x1; b = y1; return; }
        l = Math.min(l, x0); t = Math.min(t, y0); r = Math.max(r, x1); b = Math.max(b, y1);
    }

    public static void relayout() { layout = true; }

    public static EditText focused() { return focus; }
    public static void focus(EditText e) {
        EditText was = focus;
        focus = e;
        if (was != null) was.invalidate();
        if (e != null) e.invalidate();
    }
    /** Raise it for the field that has the focus, or lower it. The window ends where it begins. */
    public static void keyboard(boolean up) {
        if (up && focus == null || up == keys) return;
        keys = up;
        Glass.keys(up ? focus.actionName() : null);
        if (root instanceof Decor) ((Decor) root).floor = up ? Glass.keysTop() : h;
        relayout();
    }

    /** With a title: in an Android window, as an APK expects; without: the activity has the whole screen. */
    public static void run(Class<? extends Activity> type, String title) throws Exception {
        int size = Glass.open();
        if (size == 0) throw new IllegalStateException("no screen");
        w = size >> 16;
        h = size & 0xffff;
        a = type.getDeclaredConstructor().newInstance();
        a.performCreate();
        root = title == null ? a.getWindowView() : new Decor(a.getWindowView(), title, h);
        Canvas canvas = new Canvas();
        int[] e = new int[5];
        boolean drawn = false, moved = false;
        layout = true;
        a.performResume(front = true);
        while (!a.isFinishing()) {
            int state = keys || moved ? Glass.keysStep() : 0;
            boolean moving = (state & 2) != 0;
            if (moving || moved) damage(0, 0, w, h);
            moved = moving;
            if (layout) {
                root.measure(View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(h, View.MeasureSpec.EXACTLY));
                root.layout(0, 0, w, h);
                layout = false; // whatever the views changed of themselves on the way is in it
                damage(0, 0, w, h);
            }
            if (front && r > l) {
                int x0 = Math.max(0, l), y0 = Math.max(0, t), x1 = Math.min(w, r), y1 = Math.min(h, b);
                l = t = r = b = 0;
                canvas.begin(x0, y0, x1, y1);
                root.draw(canvas);
                if ((state & 1) != 0) Glass.keysDraw();
                Glass.show(x0, y0, x1, y1);
                if (!drawn) {
                    drawn = true;
                    System.out.println("dex: first frame " + (System.nanoTime() / 1000000 - Long.parseLong(System.getenv("DEX_BEGAN_MS"))) + " ms after the app began");
                    if (shown != null) shown.run();
                }
            }
            long at = Glass.event(e, moving ? 16 : keys ? Glass.keysWait() : -1);
            if (at == 0 && keys) typed(0, 0, 0, 0, 0);
            for (; at > 0; at = Glass.event(e, 0)) take(at, e); // all there are, then one frame
            if (at < 0) break;
        }
        if (front) a.performResume(false);
        a.performDestroy();
    }

    private static void take(long at, int[] e) {
        switch (e[0]) {
            case Glass.DOWN: case Glass.MOVE: case Glass.UP: {
                if (keys && (onKeys || e[0] == Glass.DOWN && e[3] >= Glass.keysTop())) {
                    onKeys = e[0] != Glass.UP;
                    typed(e[0], e[1], e[2], e[3], e[4]);
                    break;
                }
                int action = e[0] == Glass.DOWN ? MotionEvent.ACTION_DOWN : e[0] == Glass.UP ? MotionEvent.ACTION_UP : MotionEvent.ACTION_MOVE;
                root.dispatchTouchEvent(MotionEvent.obtain(at / 1000, action, e[2], e[3]));
                break;
            }
            case Glass.KEY_DOWN: case Glass.TEXT: // a Bluetooth keyboard
                if (focus != null) typed(e[0], e[1], e[2], e[3], e[4]);
                break;
            case Glass.LIFECYCLE:
                if (e[4] == Glass.QUIT) a.finish();
                else if (e[4] == Glass.FOCUS_LOST && front) a.performResume(front = false);
                else if (e[4] == Glass.FOCUS_GAINED) {
                    if (!front) a.performResume(front = true);
                    damage(0, 0, w, h);
                }
                break;
            default: break;
        }
    }

    private static void typed(int kind, int code, int x, int y, int value) {
        int[] io = {focus.getSelectionStart(), 0};
        String was = focus.getText().toString(), now = Glass.keysTyped(kind, code, x, y, value, was, io);
        if (now != null || io[0] != focus.getSelectionStart()) focus.typed(now == null ? was : now, io[0]);
        if ((io[1] & 2) != 0) damage(0, Glass.keysTop() - 160, w, h); // the letter over a key stands above the keys
        if ((io[1] & 1) != 0 && !focus.act()) keyboard(false);
    }

    private Host() {}
}
