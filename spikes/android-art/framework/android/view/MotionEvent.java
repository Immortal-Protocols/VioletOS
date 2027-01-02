package android.view;

public final class MotionEvent {
    public static final int ACTION_DOWN = 0, ACTION_UP = 1, ACTION_MOVE = 2, ACTION_CANCEL = 3;
    private final long time;
    private final int action;
    private float x, y;

    private MotionEvent(long time, int action, float x, float y) { this.time = time; this.action = action; this.x = x; this.y = y; }
    /** Not Android's signature: made by violet.Host. */
    public static MotionEvent obtain(long time, int action, float x, float y) { return new MotionEvent(time, action, x, y); }

    public int getAction() { return action; }
    public int getActionMasked() { return action; }
    public float getX() { return x; }
    public float getY() { return y; }
    public long getEventTime() { return time; }
    public void offsetLocation(float dx, float dy) { x += dx; y += dy; }
}
