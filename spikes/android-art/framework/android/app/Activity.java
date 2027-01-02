package android.app;

import android.content.Context;
import android.os.Bundle;
import android.view.LayoutInflater;
import android.view.View;

public class Activity extends Context {
    private View content;
    private boolean finishing;

    protected void onCreate(Bundle state) {}
    protected void onStart() {}
    protected void onResume() {}
    protected void onPause() {}
    protected void onStop() {}
    protected void onDestroy() {}

    public void setContentView(View v) { content = v; }
    public void setContentView(int layout) { setContentView(getLayoutInflater().inflate(layout, null)); }
    public LayoutInflater getLayoutInflater() { return LayoutInflater.from(this); }
    public <T extends View> T findViewById(int id) { return content == null ? null : content.findViewById(id); }
    public void finish() { finishing = true; }
    public boolean isFinishing() { return finishing; }

    // What violet.Host calls (not Android's API).
    public final void performCreate() {
        onCreate(null);
        if (content == null) throw new IllegalStateException(getClass().getName() + " set no content view");
    }
    public final void performResume(boolean front) {
        if (front) { onStart(); onResume(); } else { onPause(); onStop(); }
    }
    public final void performDestroy() { onDestroy(); }
    public final View getWindowView() { return content; }
}
