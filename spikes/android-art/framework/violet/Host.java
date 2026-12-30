package violet;

import android.app.Activity;
import android.graphics.Canvas;
import android.view.MotionEvent;
import android.view.View;

/** Runs one Activity: its life, layout, drawing and touches, on the calling thread. */
public final class Host {
    private static int l, t, r, b; // what is to be drawn again; empty when r <= l
    private static boolean layout;
    /** Run once the first frame is on the screen. */
    public static Runnable shown;

    /** The rectangle, in the window, is out of date. */
    public static void damage(int x0, int y0, int x1, int y1) {
        if (x1 <= x0 || y1 <= y0) return;
        if (r <= l) { l = x0; t = y0; r = x1; b = y1; return; }
        l = Math.min(l, x0); t = Math.min(t, y0); r = Math.max(r, x1); b = Math.max(b, y1);
    }

    public static void relayout() { layout = true; }

    public static void run(Class<? extends Activity> type) throws Exception {
        int size = Glass.open();
        if (size == 0) throw new IllegalStateException("no screen");
        int w = size >> 16, h = size & 0xffff;
        Activity a = type.getDeclaredConstructor().newInstance();
        a.performCreate();
        View root = a.getWindowView();
        Canvas canvas = new Canvas();
        int[] e = new int[5];
        boolean front = false, drawn = false;
        layout = true;
        a.performResume(front = true);
        while (!a.isFinishing()) {
            if (layout) {
                layout = false;
                root.measure(View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY), View.MeasureSpec.makeMeasureSpec(h, View.MeasureSpec.EXACTLY));
                root.layout(0, 0, w, h);
                damage(0, 0, w, h);
            }
            if (front && r > l) {
                int x0 = Math.max(0, l), y0 = Math.max(0, t), x1 = Math.min(w, r), y1 = Math.min(h, b);
                l = t = r = b = 0;
                Glass.clip(x0, y0, x1, y1);
                root.draw(canvas);
                Glass.show(x0, y0, x1, y1);
                if (!drawn) {
                    drawn = true;
                    System.out.println("dex: first frame " + (System.nanoTime() / 1000000 - Long.parseLong(System.getenv("DEX_BEGAN_MS"))) + " ms after the app began");
                    if (shown != null) shown.run();
                }
            }
            long at = Glass.event(e, -1);
            if (at < 0) break;
            switch (e[0]) {
                case Glass.DOWN: case Glass.MOVE: case Glass.UP: {
                    int action = e[0] == Glass.DOWN ? MotionEvent.ACTION_DOWN : e[0] == Glass.UP ? MotionEvent.ACTION_UP : MotionEvent.ACTION_MOVE;
                    root.dispatchTouchEvent(MotionEvent.obtain(at / 1000, action, e[2], e[3]));
                    break;
                }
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
        if (front) a.performResume(false);
        a.performDestroy();
    }

    private Host() {}
}
