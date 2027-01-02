import android.app.Activity;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Typeface;
import android.os.Bundle;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;

/** An ordinary Android activity: a counter, and a pad to draw on with a finger. */
public class SketchActivity extends Activity {
    private int taps;

    static class Pad extends View {
        private final Paint paint = new Paint(Paint.ANTI_ALIAS_FLAG);
        private float[] points = new float[512];
        private int n;

        Pad(Context c) { super(c); }

        void clear() { n = 0; invalidate(); }

        private void add(float x, float y) {
            if (n + 2 > points.length) points = java.util.Arrays.copyOf(points, 2 * n);
            points[n++] = x;
            points[n++] = y;
        }

        @Override protected void onDraw(Canvas c) {
            paint.setColor(Color.WHITE);
            c.drawRoundRect(0, 0, getWidth(), getHeight(), 32, 32, paint);
            paint.setColor(Color.rgb(0x6c, 0x4c, 0xf0));
            paint.setStrokeWidth(14);
            for (int i = 2; i + 1 < n; i += 2)
                if (points[i] >= 0 && points[i - 2] >= 0) c.drawLine(points[i - 2], points[i - 1], points[i], points[i + 1], paint);
            for (int i = 0; i + 1 < n; i += 2) if (points[i] >= 0) c.drawCircle(points[i], points[i + 1], 7, paint);
        }

        @Override public boolean onTouchEvent(MotionEvent e) {
            if (e.getAction() == MotionEvent.ACTION_DOWN) add(-1, -1); // a new stroke
            float x = Math.max(8, Math.min(getWidth() - 8, e.getX())), y = Math.max(8, Math.min(getHeight() - 8, e.getY()));
            add(x, y);
            invalidate();
            if (e.getAction() == MotionEvent.ACTION_UP) System.out.println("dex: stroke ended, " + n / 2 + " points");
            return true;
        }
    }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setBackgroundColor(Color.rgb(0xe9, 0xe7, 0xf2));
        page.setPadding(48, 120, 48, 64);

        TextView title = new TextView(this);
        title.setText("Hello from Android code");
        title.setTextSize(0, 48);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setTextColor(Color.rgb(0x24, 0x1a, 0x4a));
        page.addView(title);

        final TextView count = new TextView(this);
        count.setText("Not tapped yet");
        count.setTextSize(0, 34);
        count.setTextColor(Color.rgb(0x5a, 0x52, 0x78));
        count.setPadding(0, 16, 0, 40);
        page.addView(count);

        final Pad pad = new Pad(this);
        LinearLayout row = new LinearLayout(this);
        Button tap = new Button(this);
        tap.setText("Tap me");
        tap.setOnClickListener(v -> {
            taps++;
            count.setText(taps == 1 ? "Tapped once" : "Tapped " + taps + " times");
            System.out.println("dex: tapped " + taps);
        });
        LinearLayout.LayoutParams half = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1);
        half.setMargins(0, 0, 24, 0);
        row.addView(tap, half);
        Button clear = new Button(this);
        clear.setText("Clear");
        clear.setOnClickListener(v -> pad.clear());
        row.addView(clear, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        page.addView(row);

        LinearLayout.LayoutParams rest = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1);
        rest.setMargins(0, 40, 0, 0);
        page.addView(pad, rest);
        setContentView(page);
    }

    @Override protected void onResume() { super.onResume(); System.out.println("dex: resumed"); }
    @Override protected void onPause() { super.onPause(); System.out.println("dex: paused"); }
}
