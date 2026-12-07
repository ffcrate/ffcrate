import WidgetKit

// Compile into the containing app target and export this function for the native host.
@_cdecl("ffcrate_widget_refresh")
public func ffcrateWidgetRefresh(_ kind: UnsafePointer<CChar>) {
    WidgetCenter.shared.reloadTimelines(ofKind: String(cString: kind))
}
