package violet;

import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.view.View;
import android.view.ViewGroup;

/** The window an APK's activity stands in: under the status bar, with Material's light ground and dark title bar, above the keyboard. */
final class Decor extends ViewGroup {
    private static final int STATUS = 72, BAR = (int) (56 * Apk.DENSITY);
    private final String title;
    private final Paint ground = new Paint(), bar = new Paint(), ink = new Paint();
    /** Where the keyboard begins. */
    int floor;

    Decor(View content, String title, int floor) {
        super(content.getContext());
        this.title = title;
        this.floor = floor;
        ground.setColor(0xfffafafa);
        bar.setColor(0xff212121);
        ink.setColor(0xffffffff);
        ink.setTextSize(20 * Apk.DENSITY);
        ink.setTypeface(Typeface.DEFAULT_BOLD);
        addView(content, new LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT));
    }
    @Override protected void onMeasure(int w, int h) {
        setMeasuredDimension(MeasureSpec.getSize(w), MeasureSpec.getSize(h));
        getChildAt(0).measure(w, MeasureSpec.makeMeasureSpec(floor - STATUS - BAR, MeasureSpec.EXACTLY));
    }
    @Override protected void onLayout(boolean changed, int l, int t, int r, int b) { getChildAt(0).layout(0, STATUS + BAR, r, floor); }
    @Override protected void onDraw(Canvas c) {
        c.drawRect(0, 0, getWidth(), getHeight(), ground);
        c.drawRect(0, 0, getWidth(), STATUS + BAR, bar);
        c.drawText(title, 16 * Apk.DENSITY, STATUS + (BAR - ink.ascent() - ink.descent()) / 2, ink);
    }
}
