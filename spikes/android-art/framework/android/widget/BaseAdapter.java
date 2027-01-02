package android.widget;

public abstract class BaseAdapter implements ListAdapter {
    public void notifyDataSetChanged() { violet.Host.relayout(); } // the list reads its adapter anew
}
