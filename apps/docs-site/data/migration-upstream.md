## framework/react components
```TSX OrderRow.tsx
export function OrderRow({ title, urgent }: { title: string; urgent: boolean }) {
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
      <span>{title}</span>
      {urgent && <span>Urgent</span>}
    </div>
  );
}
```

## framework/react state
```TSX Counter.tsx
import { useState } from "react";

export function Counter() {
  const [count, setCount] = useState(0);
  return <button onClick={() => setCount(n => n + 1)}>Count {count}</button>;
}
```

## framework/react forms
```TSX Amount.tsx
import { useState } from "react";

export function Amount() {
  const [draft, setDraft] = useState("");
  const [saved, setSaved] = useState(0);
  const amount = Number(draft);
  const valid = /^\+?\d+$/.test(draft.trim()) && amount > 0 && amount <= 4_294_967_295;
  return (
    <form onSubmit={event => {
      event.preventDefault();
      if (valid) setSaved(amount);
    }}>
      <label>Quantity <input value={draft} onChange={event => setDraft(event.target.value)} /></label>
      {!valid && <p>Enter a positive integer</p>}
      <button disabled={!valid}>Save</button>
      <p>Saved {saved}</p>
    </form>
  );
}
```

## framework/react-native tap
```TSX PressCounter.tsx
import { useState } from "react";
import { Pressable, Text } from "react-native";

export function PressCounter() {
  const [presses, setPresses] = useState(0);
  return (
    <Pressable accessibilityRole="button" onPress={() => setPresses(n => n + 1)}>
      <Text>Presses {presses}</Text>
    </Pressable>
  );
}
```

## framework/expo router
```TSX app/orders/[id].tsx
import { useLocalSearchParams } from "expo-router";
import { Text } from "react-native";

export default function OrderPage() {
  const { id } = useLocalSearchParams<{ id: string }>();
  const number = Number(id);
  const valid = /^\+?\d+$/.test(id) && Number.isSafeInteger(number) && number > 0;
  return <Text>{valid ? "Order " + number : "Order not found"}</Text>;
}
```

## framework/vue template
```Vue OrderRow.vue
<script setup lang="ts">
defineProps<{ title: string; urgent: boolean }>();
</script>
<template>
  <div style="display: flex; align-items: center; gap: 8px">
    <span>{{ title }}</span>
    <span v-if="urgent">Urgent</span>
  </div>
</template>
```

## framework/angular template
```TypeScript order-row.component.ts
import { Component, input } from "@angular/core";

@Component({
  selector: "order-row",
  template: `
    <div style="display: flex; align-items: center; gap: 8px">
      <span>{{ title() }}</span>
      @if (urgent()) { <span>Urgent</span> }
    </div>`,
})
export class OrderRow {
  readonly title = input.required<string>();
  readonly urgent = input.required<boolean>();
}
```

## framework/flutter widgets
```Dart order_row.dart
import 'package:flutter/widgets.dart';

class OrderRow extends StatelessWidget {
  const OrderRow({super.key, required this.title, required this.urgent});
  final String title;
  final bool urgent;

  @override
  Widget build(BuildContext context) => Row(
    children: [Text(title), if (urgent) const Text('Urgent')],
  );
}
```

## framework/swift views
```Swift OrderRow.swift
import SwiftUI

struct OrderRow: View {
    let title: String
    let urgent: Bool

    var body: some View {
        HStack {
            Text(title)
            if urgent { Text("Urgent") }
        }
    }
}
```

## framework/kotlin-multiplatform tree
```Kotlin OrderRow.kt
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable

@Composable
fun OrderRow(title: String, urgent: Boolean) {
    Row {
        Text(title)
        if (urgent) Text("Urgent")
    }
}
```

## framework/kotlin compose
```Kotlin OrderRows.kt
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key

data class Order(val id: Long, val title: String)

@Composable
fun Orders(orders: List<Order>) {
    Column { orders.forEach { order -> key(order.id) { Text(order.title) } } }
}
```

## framework/java bindings
```Java Counter.java
import javax.swing.*;

final class Counter extends JPanel {
    private int count;

    Counter() {
        setLayout(new BoxLayout(this, BoxLayout.Y_AXIS));
        var status = new JLabel("Count 0");
        var increment = new JButton("Add");
        var reset = new JButton("Reset");
        increment.addActionListener(event -> status.setText("Count " + ++count));
        reset.addActionListener(event -> {
            count = 0;
            status.setText("Count 0");
        });
        add(status);
        add(increment);
        add(reset);
    }
}
```

## framework/objective-c views
```Objective-C OrderRow.m
#import <UIKit/UIKit.h>

static UIView *OrderRow(NSString *title, BOOL urgent) {
    UILabel *label = [UILabel new];
    label.text = title;
    UIStackView *row = [[UIStackView alloc] initWithArrangedSubviews:@[label]];
    if (urgent) {
        UILabel *badge = [UILabel new];
        badge.text = @"Urgent";
        [row addArrangedSubview:badge];
    }
    return row;
}
```

## framework/slint component
```Slint order-row.slint
export component OrderRow inherits Rectangle {
    in property <string> title;
    in property <bool> urgent;

    HorizontalLayout {
        Text { text: root.title; }
        if root.urgent : Text { text: "Urgent"; }
    }
}
```

## framework/egui trees
```Rust counter.rs
fn counter(ui: &mut egui::Ui, count: &mut u32) {
    ui.label(format!("Count {count}"));
    if ui.button("Add").clicked() { *count = count.saturating_add(1); }
    if ui.button("Reset").clicked() { *count = 0; }
}
```

## framework/nextjs pages
```TSX app/orders/[id]/page.tsx
export default async function OrderPage(
  { params }: { params: Promise<{ id: string }> },
) {
  const { id } = await params;
  return <h1>Order {id}</h1>;
}
```

## framework/nuxt pages
```Vue pages/orders/[id].vue
<script setup lang="ts">
const route = useRoute();
</script>

<template>
  <h1>Order {{ route.params.id }}</h1>
</template>
```

## framework/svelte state
```Svelte Total.svelte
<script lang="ts">
  let { boxes }: { boxes: number } = $props();
  let pieces = $derived(boxes * 12);
</script>
<p>{pieces} pieces</p>
```

## framework/solidjs signals
```TSX Materials.tsx
import { createMemo, createSignal } from "solid-js";

export function Materials() {
  const [query, setQuery] = createSignal("");
  const items = ["Paper", "Ink", "Cardboard"];
  const matches = createMemo(() =>
    items.filter(item => item.toLowerCase().includes(query().trim().toLowerCase())));
  return <>
    <label>Search materials <input value={query()} onInput={e => setQuery(e.currentTarget.value)} /></label>
    <p>{matches().join(", ")}</p>
  </>;
}
```

## framework/dioxus rsx
```Rust order_row.rs
use dioxus::prelude::*;

#[component]
fn OrderRow(title: String, urgent: bool) -> Element {
    rsx! {
        div {
            span { "{title}" }
            if urgent { span { "Urgent" } }
        }
    }
}
```

## framework/iced elms
```Rust counter.rs
enum Message { Add, Reset }

fn update(count: &mut u32, message: Message) {
    match message {
        Message::Add => *count = count.saturating_add(1),
        Message::Reset => *count = 0,
    }
}
```

## framework/tauri ipc
```Rust commands.rs
#[tauri::command]
fn open_order(id: u64) -> Result<String, String> {
    if id == 0 { return Err("Invalid order".into()); }
    Ok(format!("Order {id}"))
}
```

## framework/electron ipc
```JavaScript order.cjs
function openOrder(id) {
  if (id === 0) throw new Error("Invalid order");
  return `Order ${id}`;
}
```

## framework/qt qml
```QML OrderRow.qml
import QtQuick
import QtQuick.Layouts

RowLayout {
    required property string title
    required property bool urgent
    Text { text: parent.title }
    Text { visible: parent.urgent; text: "Urgent" }
}
```

## framework/gtk widgets
```Rust order_row.rs
use gtk4 as gtk;
use gtk::prelude::*;

fn order_row(title: &str, urgent: bool) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.append(&gtk::Label::new(Some(title)));
    if urgent { row.append(&gtk::Label::new(Some("Urgent"))); }
    row
}
```

## framework/maui xaml
```XAML CounterPage.xaml
<VerticalStackLayout xmlns="http://schemas.microsoft.com/dotnet/2021/maui">
  <Label Text="{Binding Count, StringFormat='Count {0}'}" />
  <Button Text="Add" Command="{Binding AddCommand}" />
  <Button Text="Reset" Command="{Binding ResetCommand}" />
</VerticalStackLayout>
```

## framework/wpf views
```XAML Orders.xaml
<ItemsControl xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
              ItemsSource="{Binding Orders}">
  <ItemsControl.ItemTemplate>
    <DataTemplate><TextBlock Text="{Binding Title}"/></DataTemplate>
  </ItemsControl.ItemTemplate>
</ItemsControl>
```

## framework/avalonia views
```XAML Orders.axaml
<ItemsControl xmlns="https://github.com/avaloniaui" ItemsSource="{Binding Orders}">
  <ItemsControl.ItemTemplate>
    <DataTemplate><TextBlock Text="{Binding Title}"/></DataTemplate>
  </ItemsControl.ItemTemplate>
</ItemsControl>
```

## framework/winui xaml
```XAML OrderRow.xaml
<StackPanel xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
            Orientation="Horizontal" Spacing="8">
  <TextBlock Text="{Binding Title}" />
  <TextBlock Text="Urgent" Visibility="{Binding BadgeVisibility}" />
</StackPanel>
```

## framework/ionic ui
```HTML amount.html
<ion-input label="Quantity" labelPlacement="stacked" [value]="draft"
           (ionInput)="onAmountInput($event)"></ion-input>
<ion-button [disabled]="!valid" (click)="save()">Save</ion-button>
```

## library/axios instance reference
```TypeScript orders.ts
import axios from "axios";

const api = axios.create({
  baseURL: "https://orders.example/api",
  timeout: 8000,
  headers: { Accept: "application/json" },
});

export async function loadOrder(id: number, token: string, signal?: AbortSignal) {
  const { data } = await api.get<{ id: number; title: string }>("/orders/" + id, {
    headers: { Authorization: "Bearer " + token }, signal,
  });
  return data;
}
```

## library/axios abort reference
```TypeScript order-request.ts
let current: AbortController | undefined;

export async function openOrder(id: number, token: string) {
  current?.abort();
  const controller = new AbortController();
  current = controller;
  const order = await loadOrder(id, token, controller.signal);
  if (current === controller) showOrder(order);
}
```

## library/axios files reference
```TypeScript order-pdf.ts
const response = await api.get("/orders/1042/report.pdf", {
  responseType: "blob",
  onDownloadProgress: ({ loaded, total }) => renderProgress(loaded, total),
});
await publishReport(response.data);
```

## library/react-router routes
```TSX routes.tsx
import { createBrowserRouter, useParams } from "react-router";

function Order() {
  const { id } = useParams();
  return <h1>Order {id}</h1>;
}

export const router = createBrowserRouter([
  { path: "/", element: <h1>Orders</h1> },
  { path: "/orders/:id", element: <Order /> },
  { path: "*", element: <h1>Page not found</h1> },
]);
```

## library/tanstack-query keys
```TSX Order.tsx
import type { UseQueryResult } from "@tanstack/react-query";

export function Order({ result }: { result: UseQueryResult<{ title: string }> }) {
  if (result.isPending) return <p>Loading order…</p>;
  if (result.isError) return <p>{result.error.message}</p>;
  return <h1>{result.data.title}</h1>;
}
```

## library/react-hook-form fields
```TSX Quantity.tsx
import { useForm } from "react-hook-form";

export function Quantity({ save }: { save: (value: number) => void }) {
  const form = useForm<{ draft: string }>({ mode: "onChange", defaultValues: { draft: "" } });
  const valid = (draft: string) => /^\+?\d+$/.test(draft) && +draft > 0 && +draft <= 4_294_967_295;
  return <>
    <label>Quantity <input {...form.register("draft", { validate: valid })} /></label>
    <button disabled={!form.formState.isValid} onClick={form.handleSubmit(values => save(+values.draft))}>
      Save
    </button>
  </>;
}
```

## library/gesture-handler pan
```TSX DragCard.tsx
import { Gesture, GestureDetector, GestureHandlerRootView } from "react-native-gesture-handler";
import Animated, { useAnimatedStyle, useSharedValue } from "react-native-reanimated";

export function DragCard() {
  const x = useSharedValue(0);
  const origin = useSharedValue(0);
  const pan = Gesture.Pan()
    .activeOffsetX([-12, 12])
    .failOffsetY([-10, 10])
    .maxPointers(1)
    .onUpdate(event => { x.value = origin.value + event.translationX; })
    .onFinalize((event, success) => {
      if (success) origin.value += event.translationX;
      x.value = origin.value;
    });
  const position = useAnimatedStyle(() => ({ transform: [{ translateX: x.value }] }));

  return <GestureHandlerRootView style={{ flex: 1 }}>
    <GestureDetector gesture={pan}>
      <Animated.View style={[{ width: 64, height: 64, backgroundColor: "steelblue" }, position]} />
    </GestureDetector>
  </GestureHandlerRootView>;
}
```

## library/reanimated timing
```TSX GrowBar.tsx
import { Button, View } from "react-native";
import Animated, { Easing, useSharedValue, withTiming } from "react-native-reanimated";

export function GrowBar() {
  const width = useSharedValue(80);
  const goal = useSharedValue(80);
  function grow() {
    goal.value = Math.min(goal.value + 32, 240);
    width.value = withTiming(goal.value, { duration: 300, easing: Easing.linear });
  }
  return <View style={{ alignItems: "flex-start", gap: 12 }}>
    <Animated.View style={{ width, height: 32, borderRadius: 4, backgroundColor: "steelblue" }} />
    <Button title="Grow" onPress={grow} />
  </View>;
}
```

## library/zustand store reference
```TSX revision.tsx
import { create } from "zustand";

const useRevision = create<{ value: number; refresh: () => void }>(
  set => ({ value: 0, refresh: () => set(state => ({ value: state.value + 1 })) }),
);
export function Revision() {
  const { value, refresh } = useRevision();
  return <button onClick={refresh}>Revision {value}</button>;
}
```

## library/tanstack-table rows reference
```TSX orders-table.tsx
const table = useReactTable({
  data: orders,
  columns: [{ accessorKey: "id", header: "Order" }, { accessorKey: "title", header: "Title" }],
  getRowId: order => String(order.id),
  getCoreRowModel: getCoreRowModel(),
});
```

## library/expo-camera preview reference
```TSX Scanner.tsx
import { CameraView, useCameraPermissions } from "expo-camera";
import { Button } from "react-native";

export function Scanner({ scan }: { scan: (data: string) => void }) {
  const [permission, ask] = useCameraPermissions();
  if (!permission?.granted) return <Button title="Enable camera" onPress={ask} />;
  return <CameraView facing="back" barcodeScannerSettings={{ barcodeTypes: ["qr"] }}
    onBarcodeScanned={event => scan(event.data)} />;
}
```

## library/react-testing-library semantics reference
```TSX counter.test.tsx
const user = userEvent.setup();
render(<Counter />);
await user.click(screen.getByRole("button", { name: "Count 0" }));
expect(screen.getByRole("button", { name: "Count 1" })).toBeVisible();
```

## library/react-navigation stack
```TSX StackTutorial.tsx
import { NavigationContainer } from "@react-navigation/native";
import { createNativeStackNavigator } from "@react-navigation/native-stack";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Button, Text, View } from "react-native";

type Routes = { Home: undefined; Details: undefined };
const Stack = createNativeStackNavigator<Routes>();

function Home({ navigation }: NativeStackScreenProps<Routes, "Home">) {
  return <Button title="Open Details" onPress={() => navigation.push("Details")} />;
}

function Details({ navigation }: NativeStackScreenProps<Routes, "Details">) {
  return <View>
    <Text>Details</Text>
    <Button title="Open Details again" onPress={() => navigation.push("Details")} />
    <Button title="Go back" onPress={() => navigation.goBack()} />
  </View>;
}

export function StackTutorial() {
  return <NavigationContainer>
    <Stack.Navigator>
      <Stack.Screen name="Home" component={Home} />
      <Stack.Screen name="Details" component={Details} />
    </Stack.Navigator>
  </NavigationContainer>;
}
```

## library/nativewind classes
```TSX StatusScreen.tsx
import { Text, View } from "react-native";

export function StatusScreen() {
  return (
    <View className="flex flex-1 items-center justify-center bg-white">
      <Text className="text-xl font-bold text-blue-500">Ready to ship</Text>
    </View>
  );
}
```
