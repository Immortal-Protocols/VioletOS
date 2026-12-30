package android.widget;

import android.content.Context;
import android.view.View;
import android.view.ViewGroup;

public class LinearLayout extends ViewGroup {
    public static final int HORIZONTAL = 0, VERTICAL = 1;

    public static class LayoutParams extends ViewGroup.LayoutParams {
        public float weight;
        public int leftMargin, topMargin, rightMargin, bottomMargin;
        public LayoutParams(int w, int h) { super(w, h); }
        public LayoutParams(int w, int h, float weight) { super(w, h); this.weight = weight; }
        public void setMargins(int l, int t, int r, int b) { leftMargin = l; topMargin = t; rightMargin = r; bottomMargin = b; }
    }

    private int orientation = HORIZONTAL;

    public LinearLayout(Context c) { super(c); }
    public void setOrientation(int o) { orientation = o; requestLayout(); }
    @Override protected LayoutParams generateDefaultLayoutParams() {
        return new LayoutParams(orientation == VERTICAL ? LayoutParams.MATCH_PARENT : LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT);
    }
    private static LayoutParams of(View v) {
        ViewGroup.LayoutParams p = v.getLayoutParams();
        return p instanceof LayoutParams ? (LayoutParams) p : new LayoutParams(p.width, p.height);
    }

    @Override protected void onMeasure(int w, int h) {
        boolean down = orientation == VERTICAL;
        int padW = mPaddingLeft + mPaddingRight, padH = mPaddingTop + mPaddingBottom;
        int used = down ? padH : padW, across = 0;
        float weights = 0;
        for (int i = 0; i < getChildCount(); i++) {
            LayoutParams p = of(getChildAt(i));
            int mw = p.leftMargin + p.rightMargin, mh = p.topMargin + p.bottomMargin;
            weights += p.weight;
            used += down ? mh : mw;
            if (p.weight > 0 && (down ? p.height : p.width) == 0) continue; // only what is left over
            measure(getChildAt(i), p, w, h, down ? padW + mw : used, down ? used : padH + mh);
            used += down ? getChildAt(i).getMeasuredHeight() : getChildAt(i).getMeasuredWidth();
        }
        int left = Math.max(0, MeasureSpec.getSize(down ? h : w) - used);
        for (int i = 0; i < getChildCount(); i++) {
            View v = getChildAt(i);
            LayoutParams p = of(v);
            int mw = p.leftMargin + p.rightMargin, mh = p.topMargin + p.bottomMargin;
            if (p.weight > 0) {
                int was = (down ? p.height : p.width) == 0 ? 0 : down ? v.getMeasuredHeight() : v.getMeasuredWidth();
                int along = MeasureSpec.makeMeasureSpec(was + (int) (left * p.weight / weights), MeasureSpec.EXACTLY);
                if (down) v.measure(getChildMeasureSpec(w, padW + mw, p.width), along);
                else v.measure(along, getChildMeasureSpec(h, padH + mh, p.height));
            }
            across = Math.max(across, down ? v.getMeasuredWidth() + mw + padW : v.getMeasuredHeight() + mh + padH);
        }
        if (weights > 0) used += left;
        setMeasuredDimension(resolveSize(down ? across : used, w), resolveSize(down ? used : across, h));
    }
    private static void measure(View v, LayoutParams p, int w, int h, int usedW, int usedH) {
        v.measure(getChildMeasureSpec(w, usedW, p.width), getChildMeasureSpec(h, usedH, p.height));
    }

    @Override protected void onLayout(boolean changed, int l, int t, int r, int b) {
        int x = mPaddingLeft, y = mPaddingTop;
        for (int i = 0; i < getChildCount(); i++) {
            View v = getChildAt(i);
            LayoutParams p = of(v);
            x += p.leftMargin; y += p.topMargin;
            v.layout(x, y, x + v.getMeasuredWidth(), y + v.getMeasuredHeight());
            if (orientation == VERTICAL) { x -= p.leftMargin; y += v.getMeasuredHeight() + p.bottomMargin; }
            else { y -= p.topMargin; x += v.getMeasuredWidth() + p.rightMargin; }
        }
    }
}
