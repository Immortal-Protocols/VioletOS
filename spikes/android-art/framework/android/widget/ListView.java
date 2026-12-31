package android.widget;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.util.AttributeSet;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import java.util.ArrayDeque;
import java.util.ArrayList;
import violet.Apk;

/** An adapter's items one under another; only those in sight have views. It follows the finger, and stops with it. */
public class ListView extends ViewGroup {
    public static final int TRANSCRIPT_MODE_DISABLED = 0, TRANSCRIPT_MODE_NORMAL = 1, TRANSCRIPT_MODE_ALWAYS_SCROLL = 2;
    private static final int DIVIDER = (int) Apk.DENSITY / 2;

    private ListAdapter adapter;
    private boolean fromBottom;
    private int transcript, counted;
    private int anchor, offset;          // this item's top is so far down
    private int select = -1;             // is to be put at the top
    private float fell, last;
    private boolean dragging;
    private boolean atEnd = true;        // the last item stood whole in sight
    private final ArrayDeque<View> spare = new ArrayDeque<>();

    public ListView(Context c) { super(c); }
    public ListView(Context c, AttributeSet given) { super(c, given); }

    public void setAdapter(ListAdapter a) { adapter = a; removeViews(0); spare.clear(); anchor = offset = counted = 0; requestLayout(); }
    public ListAdapter getAdapter() { return adapter; }
    public void setStackFromBottom(boolean on) { fromBottom = on; requestLayout(); }
    public void setTranscriptMode(int mode) { transcript = mode; }
    public void setSelection(int position) { select = position; requestLayout(); }
    public int getFirstVisiblePosition() { return anchor; }

    @Override protected void onMeasure(int w, int h) {
        int most = MeasureSpec.getSize(h), high = mPaddingTop + mPaddingBottom, n = adapter == null ? 0 : adapter.getCount();
        if (MeasureSpec.getMode(h) == MeasureSpec.EXACTLY) { setMeasuredDimension(MeasureSpec.getSize(w), most); return; }
        if (MeasureSpec.getMode(h) == MeasureSpec.UNSPECIFIED) n = Math.min(n, 1);
        for (int i = 0; i < n && high < most; i++) {
            View v = view(i, MeasureSpec.getSize(w));
            high += v.getMeasuredHeight() + (i > 0 ? DIVIDER : 0);
            spare.push(v);
        }
        setMeasuredDimension(MeasureSpec.getSize(w), resolveSize(high, h));
    }

    private View view(int i, int width) {
        View v = adapter.getView(i, spare.poll(), this);
        ViewGroup.LayoutParams p = v.getLayoutParams();
        v.measure(getChildMeasureSpec(MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY), mPaddingLeft + mPaddingRight, p == null ? -1 : p.width),
            p != null && p.height >= 0 ? MeasureSpec.makeMeasureSpec(p.height, MeasureSpec.EXACTLY) : MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED));
        return v;
    }

    @Override protected void onLayout(boolean changed, int l, int t, int r, int b) {
        int n = adapter == null ? 0 : adapter.getCount(), top = mPaddingTop, bottom = getHeight() - mPaddingBottom;
        for (int i = 0; i < getChildCount(); i++) spare.push(getChildAt(i));
        removeViews(0);
        if (n == 0) return;
        // One stacked from its foot keeps its end in sight when it is made shorter, as by the keyboard.
        boolean follow = n != counted && transcript == TRANSCRIPT_MODE_ALWAYS_SCROLL || fromBottom && atEnd && changed;
        if (select >= 0) { anchor = select; offset = top; select = -1; }
        if (follow) { anchor = n - 1; offset = bottom; }
        counted = n;
        anchor = Math.max(0, Math.min(anchor, n - 1));

        ArrayList<View> views = new ArrayList<>();
        int first = anchor, y = offset;
        for (int i = anchor; i < n && (y < bottom || i == anchor); i++) { View v = view(i, getWidth()); views.add(v); y += v.getMeasuredHeight() + DIVIDER; }
        int end = y - DIVIDER;
        if (first + views.size() == n && end != bottom && (end < bottom || follow)) { offset += bottom - end; end = bottom; } // no gap under the last
        while (first > 0 && offset > top) { View v = view(--first, getWidth()); views.add(0, v); offset -= v.getMeasuredHeight() + DIVIDER; }
        if (first == 0 && offset > top) { // nor above the first, unless all of them fit and stand at the foot
            boolean all = views.size() == n && end - offset <= bottom - top;
            if (!all || !fromBottom) offset = top;
        }
        while (views.size() > 1 && offset + views.get(0).getMeasuredHeight() + DIVIDER <= top) { // scrolled out of sight
            offset += views.get(0).getMeasuredHeight() + DIVIDER;
            spare.push(views.remove(0));
            first++;
        }
        anchor = first;
        y = offset;
        for (int i = 0; i < views.size() || y < bottom && first + i < n; i++) { // more, where it moved up
            View v = i < views.size() ? views.get(i) : view(first + i, getWidth());
            addView(v);
            v.layout(mPaddingLeft, y, mPaddingLeft + v.getMeasuredWidth(), y + v.getMeasuredHeight());
            y += v.getMeasuredHeight() + DIVIDER;
        }
        atEnd = first + getChildCount() == n && y - DIVIDER <= bottom;
        while (spare.size() > 8) spare.pop();
    }

    @Override protected void dispatchDraw(Canvas c) {
        super.dispatchDraw(c);
        Paint p = new Paint();
        p.setColor(0xffdedede);
        for (int i = 1; i < getChildCount(); i++) c.drawRect(mPaddingLeft, getChildAt(i).getTop() - DIVIDER, getWidth() - mPaddingRight, getChildAt(i).getTop(), p);
    }

    @Override public boolean dispatchTouchEvent(MotionEvent e) { return onTouchEvent(e); } // no item takes a touch yet
    @Override public boolean onTouchEvent(MotionEvent e) {
        if (e.getAction() == MotionEvent.ACTION_DOWN) { fell = last = e.getY(); dragging = false; }
        else if (e.getAction() == MotionEvent.ACTION_MOVE) {
            if (!dragging && Math.abs(e.getY() - fell) > 8 * Apk.DENSITY) { dragging = true; last = e.getY(); }
            int by = Math.round(e.getY() - last);
            if (dragging && by != 0) { offset += by; last += by; requestLayout(); }
        }
        return true;
    }
}
