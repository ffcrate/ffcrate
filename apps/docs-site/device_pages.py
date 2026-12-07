"""Markup for the Canvas preview and the component playgrounds."""
from html import escape


PROFILES = (("canvas", "Веб"), ("android", "Android"), ("ios", "iOS"), ("macos", "macOS"), ("windows", "Windows"))


def select(name, label, options, default=""):
    choices = "".join(f'<option value="{escape(key)}"{" selected" if key == default else ""}>{escape(text)}</option>'
                      for key, text in options)
    return f'<label class="preview-option"><span>{escape(label)}</span><select name="{escape(name)}">{choices}</select></label>'


def stage(title, device=False, *, identity="preview"):
    label = escape(title)
    keys = f"{identity}-keys"
    return f'''<div class="canvas-stage{' device-stage' if device else ''}" data-preview-stage>
      <canvas tabindex="0" data-preview-canvas role="group" aria-label="{label}" aria-describedby="{keys}">{label}</canvas>
      <textarea class="canvas-editor" tabindex="-1" data-preview-editor aria-label="Ввод текста в превью" autocomplete="off" autocapitalize="off" spellcheck="false"></textarea>
      <p data-preview-load role="status">Загружается Rust/Wasm…</p>
      <span id="{keys}" class="sr-only">Tab переключает элементы внутри сцены. F6 возвращает к настройкам.</span>
    </div>'''


def platform_picker():
    return select("device", "Профиль", PROFILES, "canvas")


def platform_tabs():
    choices = "".join(
        f'<label><input type="radio" name="device" value="{key}"{" checked" if key == "canvas" else ""}>'
        f'<span>{label}</span></label>'
        for key, label in PROFILES
    )
    return f'<fieldset class="sample-platforms"><legend class="sr-only">Профиль платформы</legend>{choices}</fieldset>'


def theme_picker():
    return select("theme", "Тема", (("site", "Как на сайте"), ("light", "Светлая"), ("dark", "Тёмная")))


def sandbox(item):
    height = min(360, max(248, item.preview_height))
    return f'''<div class="live-preview configurable component-sandbox" data-preview="sandbox:{escape(item.slug)}"
        data-preview-defer style="--preview-min-height:{height}px">
      <form class="sandbox-options" aria-label="Настройки примера" data-preview-options>
        {platform_tabs()}{theme_picker()}
        <button type="button" class="quiet" data-preview-reset>Сбросить</button>
      </form>
      {stage(f"Пример кода {item.title}", identity="sandbox")}
    </div>'''


def library_sandbox(slug, title, usage=False):
    variant = "usage" if usage else "jsx"
    identity = f"{slug}-{variant}"
    return f'''<div class="live-preview configurable library-sandbox" data-preview="library:{escape(slug)}:{variant}" data-preview-defer>
      <form class="library-sandbox-tools" aria-label="Управление превью {escape(title)}" data-preview-options>
        {platform_tabs()}
        <button type="button" class="quiet" data-preview-reset>Сбросить сцену</button>
      </form>
      {stage(title, identity=identity)}
      <output class="sandbox-dimensions" data-preview-geometry aria-label="Размеры превью"></output>
    </div>'''


def device_controls():
    return (select("scene", "Сцена", (("projects", "Projects"), ("counter", "Счётчик"),
              ("form", "Форма"), ("navigation", "Навигация"), ("select", "Select"), ("gestures", "Жесты"))) +
            select("device", "Устройство", PROFILES, "ios") +
            select("orientation", "Ориентация", (("portrait", "Вертикальная"), ("landscape", "Горизонтальная"))) +
            select("theme", "Тема", (("site", "Как на сайте"), ("light", "Светлая"), ("dark", "Тёмная"))) +
            select("zoom", "Масштаб", (("fit", "По области"), ("actual", "По ширине устройства"))))


def device_page(title, code):
    return f'''<main id="main" class="container page preview-page">
    {title}
    <section data-preview="projects" class="device-preview" aria-label="Превью приложения">
      <form class="device-toolbar" aria-label="Настройки устройства" data-preview-options>{device_controls()}
        <div class="device-actions"><button type="button" class="quiet" data-preview-reset>Сбросить</button>
        <button type="button" class="button secondary" data-preview-snapshot disabled>Скачать PNG</button></div>
      </form>
      <div class="device-meta"><output data-preview-geometry aria-live="polite"></output><a class="text-link" href="/preview/sketch/">Набросок iOS и Android →</a></div>
      {stage("Интерактивный экран устройства", device=True, identity="device")}
      <details class="notice preview-custom"><summary>Открыть свой модуль Wasm</summary>
        <p>Выберите локальную сборку с <code>ffcrate_preview::browser_preview!</code>. Для передачи имени сцены используйте параметр фабрики.</p>
        <label class="preview-option"><span>Файл WebAssembly</span><input type="file" accept=".wasm,application/wasm" data-preview-file></label>
        <button type="button" class="quiet" data-preview-stock hidden>Вернуться к встроенным сценам</button>
      </details>
    </section>
    <div class="preview-docs"><section><h2>Подключение сцены</h2>
      <p>Добавьте <code>ffcrate-preview</code> как локальную зависимость своего <code>cdylib</code>. Экспортируйте фабрику и соберите библиотеку для <code>wasm32-unknown-unknown</code>.</p>
      {code}
      <p>Для встраивания используйте <code>createDevicePreview</code> из <code>tools/preview/browser.mjs</code>.
      Полный пример подключения доступен в <a href="/libraries/preview/">описании модуля</a> и <a href="/api/rust/ffcrate_preview/">Rust API</a>.</p>
    </section><section class="notice"><span>Что показывает профиль</span>
      <p>Сцена получает размер рабочей области и тему. Canvas применяет раскладку FFCrate и передаёт указатели, прокрутку и ввод текста.</p>
      <p>Размеры и системная рамка моделируют выбранную платформу. Системные диалоги, разрешения и точное отображение шрифтов проверяются на целевом устройстве.</p>
    </section></div>
    </main>'''
