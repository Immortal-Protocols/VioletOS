package android.widget;

import android.content.Context;
import android.view.LayoutInflater;
import android.view.View;
import android.view.ViewGroup;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Each object as the text of one TextView. The list is the app's own: what it adds there shows at the next layout. */
public class ArrayAdapter<T> extends BaseAdapter {
    private final Context context;
    private final int layout, field;
    private final List<T> items;

    public ArrayAdapter(Context c, int layout, List<T> items) { this(c, layout, 0, items); }
    public ArrayAdapter(Context c, int layout, T[] items) { this(c, layout, 0, Arrays.asList(items)); }
    public ArrayAdapter(Context c, int layout) { this(c, layout, 0, new ArrayList<>()); }
    public ArrayAdapter(Context c, int layout, int field, List<T> items) { context = c; this.layout = layout; this.field = field; this.items = items; }

    public void add(T item) { items.add(item); notifyDataSetChanged(); }
    public void remove(T item) { items.remove(item); notifyDataSetChanged(); }
    public void clear() { items.clear(); notifyDataSetChanged(); }
    @Override public int getCount() { return items.size(); }
    @Override public T getItem(int i) { return items.get(i); }
    @Override public long getItemId(int i) { return i; }
    @Override public View getView(int i, View old, ViewGroup parent) {
        View v = old != null ? old : LayoutInflater.from(context).inflate(layout, parent, false);
        TextView t = field == 0 ? (TextView) v : v.findViewById(field);
        T item = getItem(i);
        t.setText(item instanceof CharSequence ? (CharSequence) item : String.valueOf(item));
        return v;
    }
}
