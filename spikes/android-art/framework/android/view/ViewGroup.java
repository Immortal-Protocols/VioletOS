package android.view;

import android.content.Context;
import android.graphics.Canvas;
import android.util.AttributeSet;
import violet.Axml;
import java.util.ArrayList;

public abstract class ViewGroup extends View {
    public static class LayoutParams {
        public static final int MATCH_PARENT = -1, WRAP_CONTENT = -2;
        public int width, height;
        public LayoutParams(int w, int h) { width = w; height = h; }
    }
    public static class MarginLayoutParams extends LayoutParams {
        public int leftMargin, topMargin, rightMargin, bottomMargin;
        public MarginLayoutParams(int w, int h) { super(w, h); }
        public MarginLayoutParams(Axml x) {
            super((int) x.length(0x010100f4, WRAP_CONTENT), (int) x.length(0x010100f5, WRAP_CONTENT));
            int all = (int) x.length(0x010100f6, 0);
            setMargins((int) x.length(0x010100f7, all), (int) x.length(0x010100f8, all), (int) x.length(0x010100f9, all), (int) x.length(0x010100fa, all));
        }
        public void setMargins(int l, int t, int r, int b) { leftMargin = l; topMargin = t; rightMargin = r; bottomMargin = b; }
    }

    private final ArrayList<View> children = new ArrayList<>();
    private View touched; // has the finger since it came down

    public ViewGroup(Context c) { super(c); }
    public ViewGroup(Context c, AttributeSet given) { super(c, given); }
    /** Android reads an AttributeSet here; this is what the inflater calls. */
    public LayoutParams generateLayoutParams(Axml x) { return new MarginLayoutParams(x); }
    @Override View find(int id) {
        View found = super.find(id);
        for (int i = 0; found == null && i < children.size(); i++) found = children.get(i).find(id);
        return found;
    }
    /** From the first one on. */
    protected final void removeViews(int first) {
        while (children.size() > first) children.remove(children.size() - 1).parent = null;
    }

    public void addView(View v) { addView(v, v.getLayoutParams() != null ? v.getLayoutParams() : generateDefaultLayoutParams()); }
    public void addView(View v, LayoutParams p) {
        if (v.parent != null) throw new IllegalStateException("The specified child already has a parent.");
        v.setLayoutParams(p);
        v.parent = this;
        children.add(v);
        requestLayout();
    }
    public int getChildCount() { return children.size(); }
    public View getChildAt(int i) { return children.get(i); }
    protected LayoutParams generateDefaultLayoutParams() { return new LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT); }

    public static int getChildMeasureSpec(int spec, int used, int wanted) {
        int room = Math.max(0, MeasureSpec.getSize(spec) - used), mode = MeasureSpec.getMode(spec);
        if (wanted >= 0) return MeasureSpec.makeMeasureSpec(wanted, MeasureSpec.EXACTLY);
        if (mode == MeasureSpec.UNSPECIFIED) return MeasureSpec.makeMeasureSpec(room, MeasureSpec.UNSPECIFIED);
        return MeasureSpec.makeMeasureSpec(room, wanted == LayoutParams.MATCH_PARENT ? mode : MeasureSpec.AT_MOST);
    }

    @Override protected abstract void onLayout(boolean changed, int l, int t, int r, int b);

    @Override protected void dispatchDraw(Canvas c) {
        for (View v : children) {
            c.save();
            c.translate(v.getLeft(), v.getTop());
            if (c.clipRect(0, 0, v.getWidth(), v.getHeight())) v.draw(c);
            c.restore();
        }
    }

    @Override public boolean dispatchTouchEvent(MotionEvent e) {
        if (e.getAction() == MotionEvent.ACTION_DOWN) {
            touched = null;
            for (int i = children.size() - 1; i >= 0; i--) {
                View v = children.get(i);
                float x = e.getX() - v.getLeft(), y = e.getY() - v.getTop();
                if (x >= 0 && y >= 0 && x < v.getWidth() && y < v.getHeight() && to(v, e)) { touched = v; return true; }
            }
            return onTouchEvent(e);
        }
        if (touched == null) return onTouchEvent(e);
        boolean took = to(touched, e);
        if (e.getAction() != MotionEvent.ACTION_MOVE) touched = null;
        return took;
    }
    private static boolean to(View v, MotionEvent e) {
        e.offsetLocation(-v.getLeft(), -v.getTop());
        boolean took = v.dispatchTouchEvent(e);
        e.offsetLocation(v.getLeft(), v.getTop());
        return took;
    }
}
