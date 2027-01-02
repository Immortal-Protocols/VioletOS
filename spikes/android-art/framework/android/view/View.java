package android.view;

import android.content.Context;
import android.graphics.Canvas;
import android.util.AttributeSet;
import violet.Axml;
import violet.Host;

public class View {
    public static final int NO_ID = -1;

    public interface OnClickListener { void onClick(View v); }

    public static class MeasureSpec {
        public static final int UNSPECIFIED = 0, EXACTLY = 1 << 30, AT_MOST = 2 << 30;
        public static int makeMeasureSpec(int size, int mode) { return size | mode; }
        public static int getMode(int spec) { return spec & 3 << 30; }
        public static int getSize(int spec) { return spec & ~(3 << 30); }
    }

    protected int mPaddingLeft, mPaddingTop, mPaddingRight, mPaddingBottom;
    private final Context context;
    private ViewGroup.LayoutParams params;
    private int left, top, right, bottom, measuredWidth, measuredHeight;
    private int id = NO_ID;
    private int background;
    private OnClickListener click;
    private boolean pressed;
    View parent;

    public View(Context c) { this(c, null); }
    /** From a layout. A view reads there what it knows; the inflater reports the rest. */
    public View(Context c, AttributeSet given) {
        context = c;
        if (given == null) return;
        Axml x = (Axml) given;
        id = x.resource(0x010100d0) != 0 ? x.resource(0x010100d0) : NO_ID;
        background = x.integer(0x010100d4, 0);
        int all = (int) x.length(0x010100d5, 0);
        mPaddingLeft = (int) x.length(0x010100d6, all);
        mPaddingTop = (int) x.length(0x010100d7, all);
        mPaddingRight = (int) x.length(0x010100d8, all);
        mPaddingBottom = (int) x.length(0x010100d9, all);
    }

    public int getId() { return id; }
    public void setId(int i) { id = i; }
    @SuppressWarnings("unchecked")
    public final <T extends View> T findViewById(int id) { return id == NO_ID ? null : (T) find(id); }
    View find(int id) { return this.id == id ? this : null; }
    public boolean requestFocus() { return false; }

    public final Context getContext() { return context; }
    public final int getLeft() { return left; }
    public final int getTop() { return top; }
    public final int getWidth() { return right - left; }
    public final int getHeight() { return bottom - top; }
    public final int getMeasuredWidth() { return measuredWidth; }
    public final int getMeasuredHeight() { return measuredHeight; }
    public ViewGroup.LayoutParams getLayoutParams() { return params; }
    public void setLayoutParams(ViewGroup.LayoutParams p) { params = p; requestLayout(); }
    public void setPadding(int l, int t, int r, int b) { mPaddingLeft = l; mPaddingTop = t; mPaddingRight = r; mPaddingBottom = b; requestLayout(); }
    public void setBackgroundColor(int c) { background = c; invalidate(); }
    public void setOnClickListener(OnClickListener l) { click = l; }
    public boolean isPressed() { return pressed; }
    public void setPressed(boolean p) { if (pressed != p) { pressed = p; invalidate(); } }

    public void requestLayout() { Host.relayout(); }
    public void invalidate() {
        int x = 0, y = 0;
        for (View v = this; v != null; v = v.parent) { x += v.left; y += v.top; }
        Host.damage(x, y, x + getWidth(), y + getHeight());
    }

    public final void measure(int w, int h) { onMeasure(w, h); }
    protected void onMeasure(int w, int h) { setMeasuredDimension(resolveSize(0, w), resolveSize(0, h)); }
    protected final void setMeasuredDimension(int w, int h) { measuredWidth = w; measuredHeight = h; }
    public static int resolveSize(int size, int spec) {
        int most = MeasureSpec.getSize(spec), mode = MeasureSpec.getMode(spec);
        return mode == MeasureSpec.EXACTLY ? most : mode == MeasureSpec.AT_MOST ? Math.min(size, most) : size;
    }
    public final void layout(int l, int t, int r, int b) {
        boolean changed = l != left || t != top || r != right || b != bottom;
        left = l; top = t; right = r; bottom = b;
        onLayout(changed, l, t, r, b);
    }
    protected void onLayout(boolean changed, int l, int t, int r, int b) {}

    public void draw(Canvas c) {
        if (background != 0) {
            android.graphics.Paint p = new android.graphics.Paint();
            p.setColor(background);
            c.drawRect(0, 0, getWidth(), getHeight(), p);
        }
        onDraw(c);
        dispatchDraw(c);
    }
    protected void onDraw(Canvas c) {}
    protected void dispatchDraw(Canvas c) {}

    public boolean dispatchTouchEvent(MotionEvent e) { return onTouchEvent(e); }
    public boolean onTouchEvent(MotionEvent e) {
        if (click == null) return false;
        boolean inside = e.getX() >= 0 && e.getY() >= 0 && e.getX() < getWidth() && e.getY() < getHeight();
        switch (e.getAction()) {
            case MotionEvent.ACTION_DOWN: setPressed(true); break;
            case MotionEvent.ACTION_MOVE: if (!inside) setPressed(false); break;
            case MotionEvent.ACTION_UP: { boolean was = pressed; setPressed(false); if (was) performClick(); break; }
            default: setPressed(false);
        }
        return true;
    }
    public boolean performClick() {
        if (click == null) return false;
        click.onClick(this);
        return true;
    }
}
