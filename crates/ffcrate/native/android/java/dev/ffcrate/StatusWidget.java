package dev.ffcrate;

import android.app.PendingIntent;
import android.appwidget.AppWidgetManager;
import android.appwidget.AppWidgetProvider;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.widget.RemoteViews;

/** Host package may subclass this provider and override kind() for separate snapshots. */
public class StatusWidget extends AppWidgetProvider {
    public String kind() { return "status"; }

    static SharedPreferences state(Context context) {
        return context.getSharedPreferences("ffcrate.widgets", Context.MODE_PRIVATE);
    }

    static Intent appRoute(Context context, String value) {
        Intent target = new Intent(context, MobileActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TOP);
        if (!value.isEmpty()) {
            Uri uri = Uri.parse(value);
            Intent lookup = new Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE).setPackage(context.getPackageName());
            if (context.getPackageManager().resolveActivity(lookup, android.content.pm.PackageManager.MATCH_DEFAULT_ONLY) == null)
                throw new IllegalArgumentException("The route is not registered by this app");
            target.setAction(Intent.ACTION_VIEW).setData(uri);
        }
        return target;
    }

    void update(Context context, AppWidgetManager manager, int[] ids) {
        SharedPreferences values = state(context);
        String prefix = kind() + ".";
        int layout = context.getResources().getIdentifier("ffcrate_status_widget", "layout", context.getPackageName());
        if (layout == 0) return;
        RemoteViews view = new RemoteViews(context.getPackageName(), layout);
        view.setTextViewText(android.R.id.text1, values.getString(prefix + "title", "FFCrate"));
        view.setTextViewText(android.R.id.text2, values.getString(prefix + "detail", ""));
        Intent target;
        try { target = appRoute(context, values.getString(prefix + "url", "")); }
        catch (IllegalArgumentException ignored) { target = appRoute(context, ""); }
        PendingIntent open = PendingIntent.getActivity(context, kind().hashCode(), target,
            PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        view.setOnClickPendingIntent(android.R.id.text1, open);
        view.setOnClickPendingIntent(android.R.id.text2, open);
        manager.updateAppWidget(ids, view);
    }

    @Override public void onUpdate(Context context, AppWidgetManager manager, int[] ids) { update(context, manager, ids); }

    static ComponentName provider(Context context, String kind) {
        AppWidgetManager manager = AppWidgetManager.getInstance(context);
        if (manager == null) return null;
        for (android.appwidget.AppWidgetProviderInfo info : manager.getInstalledProvidersForPackage(context.getPackageName(), null)) {
            try {
                Class<?> handler = Class.forName(info.provider.getClassName(), false, context.getClassLoader());
                if (StatusWidget.class.isAssignableFrom(handler)) {
                    StatusWidget instance = (StatusWidget)handler.getDeclaredConstructor().newInstance();
                    if (kind.equals(instance.kind())) return info.provider;
                }
            } catch (ReflectiveOperationException ignored) {}
        }
        return null;
    }

    static void refresh(Context context, ComponentName component) {
        int[] ids = AppWidgetManager.getInstance(context).getAppWidgetIds(component);
        if (ids.length > 0) context.sendBroadcast(new Intent(AppWidgetManager.ACTION_APPWIDGET_UPDATE).setComponent(component)
            .putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, ids));
    }
}
