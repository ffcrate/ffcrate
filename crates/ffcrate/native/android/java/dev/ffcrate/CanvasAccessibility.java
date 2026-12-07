package dev.ffcrate;

import android.content.Context;
import android.graphics.Rect;
import android.os.Build;
import android.os.Bundle;
import android.util.SparseArray;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewParent;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityManager;
import android.view.accessibility.AccessibilityNodeInfo;
import android.view.accessibility.AccessibilityNodeProvider;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import org.json.JSONArray;
import org.json.JSONException;

final class CanvasAccessibility extends AccessibilityNodeProvider {
    interface Bridge {
        byte[] snapshot(long window);
        boolean action(long window, long key, int action, byte[] text);
    }

    private final View view;
    private final AccessibilityManager manager;
    private final Bridge bridge;
    private final HashMap<Long, Integer> ids = new HashMap<>();
    private final SparseArray<Item> tree = new SparseArray<>();
    private final ArrayList<Integer> roots = new ArrayList<>();
    private long window;
    private String previous = "";
    private int next = 1;
    private int accessibilityFocus = View.NO_ID;
    private int hover = View.NO_ID;
    private int inputFocus = View.NO_ID;

    CanvasAccessibility(View view, Bridge bridge) {
        this.view = view; this.bridge = bridge;
        manager = view.getContext().getSystemService(AccessibilityManager.class);
    }

    private static final class Item {
        final long key;
        final long parent;
        final int role, flags, checked;
        final Rect bounds;
        final String name, value;
        final ArrayList<Integer> children = new ArrayList<>();
        Item(JSONArray json, float scale) throws JSONException {
            key = Long.parseUnsignedLong(json.getString(0));
            parent = Long.parseUnsignedLong(json.getString(1));
            role = json.getInt(2); flags = json.getInt(3); checked = json.getInt(4);
            double x = json.getDouble(5), y = json.getDouble(6);
            bounds = new Rect((int)Math.floor(x * scale), (int)Math.floor(y * scale),
                (int)Math.ceil((x + json.getDouble(7)) * scale), (int)Math.ceil((y + json.getDouble(8)) * scale));
            name = json.getString(9); value = json.getString(10);
        }
        boolean has(int flag) { return (flags & flag) != 0; }
    }

    void update(long window, float scale) {
        if (!manager.isEnabled()) return;
        byte[] bytes = bridge.snapshot(window);
        if (bytes == null) return;
        String packet = new String(bytes, StandardCharsets.UTF_8);
        int previousFocus = inputFocus;
        if (this.window != window) {
            ids.clear(); previous = "";
            accessibilityFocus = hover = View.NO_ID;
            this.window = window;
        }
        if (previous.equals(packet)) return;
        try {
            JSONArray rows = new JSONArray(packet);
            tree.clear(); roots.clear(); inputFocus = View.NO_ID;
            HashSet<Long> present = new HashSet<>();
            for (int i = 0; i < rows.length(); ++i) {
                Item item = new Item(rows.getJSONArray(i), scale);
                Integer id = ids.get(item.key);
                if (id == null) { id = next++; ids.put(item.key, id); }
                tree.put(id, item);
                present.add(item.key);
                if (item.has(4)) inputFocus = id;
            }
            ids.keySet().retainAll(present);
            // Use paint order for reading and traversal even after items move.
            for (int i = 0; i < rows.length(); ++i) {
                Integer id = ids.get(Long.parseUnsignedLong(rows.getJSONArray(i).getString(0)));
                Item item = tree.get(id);
                Integer parent = ids.get(item.parent);
                if (parent == null) roots.add(id); else tree.get(parent).children.add(id);
            }
            if (tree.get(accessibilityFocus) == null) accessibilityFocus = View.NO_ID;
            if (tree.get(hover) == null) hover = View.NO_ID;
            previous = packet;
            announce(View.NO_ID, AccessibilityEvent.TYPE_WINDOW_CONTENT_CHANGED);
            if (inputFocus != previousFocus && inputFocus != View.NO_ID) announce(inputFocus, AccessibilityEvent.TYPE_VIEW_FOCUSED);
        } catch (JSONException | NumberFormatException ignored) {
            tree.clear(); roots.clear();
        }
    }

    @Override public AccessibilityNodeInfo createAccessibilityNodeInfo(int id) {
        if (id == View.NO_ID) {
            AccessibilityNodeInfo host = AccessibilityNodeInfo.obtain(view);
            view.onInitializeAccessibilityNodeInfo(host);
            for (int child : roots) host.addChild(view, child);
            return host;
        }
        Item item = tree.get(id);
        if (item == null) return null;
        AccessibilityNodeInfo node = AccessibilityNodeInfo.obtain(view, id);
        Integer parent = ids.get(item.parent);
        if (parent == null) node.setParent(view); else node.setParent(view, parent);
        for (int child : item.children) node.addChild(view, child);
        node.setPackageName(view.getContext().getPackageName());
        node.setClassName(className(item.role));
        if (item.has(32)) {
            node.setText(item.value);
            if (Build.VERSION.SDK_INT >= 26 && item.value.isEmpty()) node.setHintText(item.name);
        } else if (item.role == 2 || item.role == 3) {
            node.setText(item.value.isEmpty() ? item.name : item.value);
        }
        if (item.role != 2 && item.role != 3 && !item.name.isEmpty()) node.setContentDescription(item.name);
        node.setVisibleToUser(view.isShown());
        node.setEnabled(item.has(1));
        node.setFocusable(item.has(2));
        node.setFocused(item.has(4));
        node.setSelected(item.has(8));
        node.setClickable(item.has(16) || item.has(32));
        node.setEditable(item.has(32));
        node.setPassword(item.role == 12);
        node.setCheckable(item.checked >= 0);
        node.setChecked(item.checked == 1);
        node.setAccessibilityFocused(id == accessibilityFocus);
        if (Build.VERSION.SDK_INT >= 28) node.setHeading(item.role == 3 || item.role == 20);
        if (Build.VERSION.SDK_INT >= 30 && item.checked == 2) node.setStateDescription("Mixed");
        if (item.role == 14 && !item.value.isEmpty()) {
            node.setRangeInfo(AccessibilityNodeInfo.RangeInfo.obtain(AccessibilityNodeInfo.RangeInfo.RANGE_TYPE_PERCENT,
                0, 100, Float.parseFloat(item.value)));
        }
        Rect bounds = new Rect(item.bounds);
        if (parent != null) bounds.offset(-tree.get(parent).bounds.left, -tree.get(parent).bounds.top);
        node.setBoundsInParent(bounds);
        int[] location = new int[2];
        view.getLocationOnScreen(location);
        bounds.set(item.bounds); bounds.offset(location[0], location[1]);
        node.setBoundsInScreen(bounds);
        node.addAction(id == accessibilityFocus ? AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS
            : AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS);
        if (item.has(1) && item.has(2)) node.addAction(AccessibilityNodeInfo.ACTION_FOCUS);
        if (item.has(1) && node.isClickable()) node.addAction(AccessibilityNodeInfo.ACTION_CLICK);
        if (item.has(1) && item.has(32)) node.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SET_TEXT);
        if (item.role == 15) {
            node.setScrollable(true);
            node.addAction(AccessibilityNodeInfo.ACTION_SCROLL_FORWARD);
            node.addAction(AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD);
        }
        return node;
    }

    private String className(int role) {
        switch (role) {
            case 2: case 3: return "android.widget.TextView";
            case 4: case 5: return "android.widget.Button";
            case 6: return "android.widget.CheckBox";
            case 7: case 9: return "android.widget.RadioButton";
            case 8: return "android.widget.Switch";
            case 10: case 11: case 12: return "android.widget.EditText";
            case 13: return "android.widget.ImageView";
            case 14: return "android.widget.ProgressBar";
            case 15: return "android.widget.ScrollView";
            case 16: return "android.widget.ListView";
            case 23: return "android.widget.Spinner";
            default: return "android.view.ViewGroup";
        }
    }

    @Override public AccessibilityNodeInfo findFocus(int type) {
        int id = type == AccessibilityNodeInfo.FOCUS_ACCESSIBILITY ? accessibilityFocus : inputFocus;
        return id == View.NO_ID ? null : createAccessibilityNodeInfo(id);
    }

    @Override public boolean performAction(int id, int action, Bundle args) {
        if (id == View.NO_ID) return view.performAccessibilityAction(action, args);
        Item item = tree.get(id);
        if (item == null) return false;
        switch (action) {
            case AccessibilityNodeInfo.ACTION_ACCESSIBILITY_FOCUS:
                if (id == accessibilityFocus) return false;
                int old = accessibilityFocus;
                accessibilityFocus = id;
                if (old != View.NO_ID) announce(old, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
                announce(id, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUSED);
                return true;
            case AccessibilityNodeInfo.ACTION_CLEAR_ACCESSIBILITY_FOCUS:
                if (id != accessibilityFocus) return false;
                accessibilityFocus = View.NO_ID;
                announce(id, AccessibilityEvent.TYPE_VIEW_ACCESSIBILITY_FOCUS_CLEARED);
                return true;
            case AccessibilityNodeInfo.ACTION_FOCUS: return send(item, 1, "");
            case AccessibilityNodeInfo.ACTION_CLICK: {
                boolean activated = send(item, item.has(32) ? 1 : 2, "");
                if (activated) announce(id, AccessibilityEvent.TYPE_VIEW_CLICKED);
                return activated;
            }
            case AccessibilityNodeInfo.ACTION_SET_TEXT: {
                CharSequence text = args == null ? null : args.getCharSequence(AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE);
                return text != null && send(item, 3, text.toString());
            }
            case AccessibilityNodeInfo.ACTION_SCROLL_FORWARD: return send(item, 4, "");
            case AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD: return send(item, 5, "");
            default: return false;
        }
    }

    boolean hover(MotionEvent event) {
        if (!manager.isTouchExplorationEnabled()) return false;
        int target = View.NO_ID;
        if (event.getActionMasked() != MotionEvent.ACTION_HOVER_EXIT) {
            int x = (int)event.getX(), y = (int)event.getY();
            for (int i = tree.size() - 1; i >= 0; --i) {
                Item entry = tree.valueAt(i);
                if (entry.bounds.contains(x, y) && (!entry.name.isEmpty() || entry.has(2))) {
                    target = tree.keyAt(i); break;
                }
            }
        }
        if (target != hover) {
            if (target != View.NO_ID) announce(target, AccessibilityEvent.TYPE_VIEW_HOVER_ENTER);
            if (hover != View.NO_ID) announce(hover, AccessibilityEvent.TYPE_VIEW_HOVER_EXIT);
            hover = target;
        }
        return target != View.NO_ID;
    }

    private boolean send(Item item, int operation, String text) {
        return bridge.action(window, item.key, operation, text.getBytes(StandardCharsets.UTF_8));
    }

    private void announce(int id, int type) {
        ViewParent parent = view.getParent();
        if (parent == null || !manager.isEnabled()) return;
        AccessibilityEvent event = AccessibilityEvent.obtain(type);
        event.setPackageName(view.getContext().getPackageName());
        if (id == View.NO_ID) {
            event.setSource(view);
            event.setContentChangeTypes(AccessibilityEvent.CONTENT_CHANGE_TYPE_SUBTREE);
        } else {
            Item item = tree.get(id);
            if (item == null) return;
            event.setSource(view, id);
            event.setClassName(className(item.role));
            event.setContentDescription(item.name);
            event.setEnabled(item.has(1));
        }
        parent.requestSendAccessibilityEvent(view, event);
    }
}
