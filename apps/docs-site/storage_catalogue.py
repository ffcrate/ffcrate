"""Storage references reviewed alongside the generated ecosystem snapshot."""

from dataclasses import dataclass


MMKV = {
    "source": "external",
    "key": "mmkv",
    "title": "MMKV",
    "group": "Хранение данных",
    "url": "https://github.com/Tencent/MMKV",
    "package": "Tencent/MMKV",
    "summary": "Синхронное хранилище ключей и значений с отображением файлов в память. Android, iOS, macOS, Windows, POSIX и HarmonyOS NEXT.",
}


@dataclass(frozen=True)
class Comparison:
    references: tuple[tuple[str, str, str], ...]
    use: str
    proposal: str


STORAGE_GROUPS = (
    ("data-stores", "Настройки, секреты и записи", (
        Comparison((("external", "mmkv", "MMKV"),),
                   "Частые чтения небольших типизированных значений. Нативное ядро использует `mmap` и кодирование на основе Protobuf. Есть отдельные экземпляры и режим доступа из нескольких процессов.",
                   "`ffcrate-storage` даёт синхронный доступ, отдельные файлы профилей, атомарные пакеты и подписки. Межпроцессный доступ открывает актуальный снимок под блокировкой."),
        Comparison((("expo", "async-storage", "AsyncStorage"),),
                   "Асинхронное хранение ключей и строк без шифрования. Подходит для настроек и некритичного состояния. Движок хранения зависит от платформы и версии пакета.",
                   "Взять явное завершение операций и пакетную запись. Для веб-адаптера использовать транзакции IndexedDB."),
        Comparison((("flutter", "package/shared_preferences", "shared_preferences"),),
                   "Простые настройки через платформенные службы. `SharedPreferencesWithCache` даёт синхронное чтение после загрузки, `SharedPreferencesAsync` читает данные у хоста. Кеши разных экземпляров могут расходиться.",
                   "Держать один снимок настроек на профиль и доставлять изменения подписчикам. Подтверждать сохранение отдельно от обновления UI."),
        Comparison((("expo", "sqlite", "Expo SQLite и kv-store"),),
                   "Локальные таблицы, индексы, транзакции и подготовленные SQL-запросы. `kv-store` использует тот же движок. Веб-сборке Expo нужны Wasm и заголовки для `SharedArrayBuffer`.",
                   "`ffcrate-db` выполняет составные типизированные запросы в системной SQLite. Наблюдаемые страницы записей используют IndexedDB в браузере."),
        Comparison((("expo", "securestore", "Expo SecureStore"),),
                   "Небольшие секреты в Keychain на iOS и в зашифрованных SharedPreferences с ключами Android Keystore. Доступ и восстановление зависят от платформы и политики аутентификации.",
                   "`ffcrate-secrets` хранит секреты в Keychain, Android Keystore или Credential Manager. Биометрическая защита самого секрета доступна на Apple и Android."),
        Comparison((("expo", "local-authentication", "Expo LocalAuthentication"),
                    ("flutter", "package/local_auth", "Flutter local_auth")),
                   "Проверка доступности биометрии и системный диалог для отпечатка или лица. Flutter также поддерживает macOS и Windows.",
                   "`ffcrate-local-auth` запрашивает присутствие владельца через LocalAuthentication, BiometricPrompt или Windows Hello. Windows Hello допускает системный PIN."),
    )),
    ("file-apis", "Файлы, вложения и кеш", (
        Comparison((("expo", "filesystem", "Expo FileSystem"), ("expo", "filesystem-legacy", "FileSystem (legacy)"),
                    ("flutter", "sdk/dart-io", "dart:io"), ("flutter", "sdk/file", "package:file")),
                   "Чтение и запись файлов, каталоги и потоки. Expo FileSystem предлагает `File`, `Directory` и `Paths`, legacy сохраняет прежний процедурный API. `dart:io` даёт нативный ввод-вывод, `package:file` добавляет заменяемую файловую систему и реализацию в памяти.",
                   "`ffcrate-files` предоставляет объекты `File`, `Directory`, `Paths`, потоковое чтение и атомарное сохранение."),
        Comparison((("flutter", "package/path_provider", "path_provider"), ("flutter", "package/xdg_directories", "xdg_directories")),
                   "Пути для данных приложения, временных файлов и кеша. `xdg_directories` покрывает соглашения XDG на Linux.",
                   "`Paths` предоставляет каталоги для постоянных данных, кеша и временных файлов. Мобильный хост выдаёт каталоги внутри песочницы приложения."),
        Comparison((("expo", "document-picker", "Expo DocumentPicker"), ("expo", "imagepicker", "Expo ImagePicker"),
                    ("flutter", "package/file_selector", "file_selector"),
                    ("flutter", "package/cross_file", "cross_file")),
                   "DocumentPicker и file_selector дают открыть файл через системный интерфейс. `cross_file` представляет файл или браузерный Blob за общим API чтения. Доступность сохранения и выбора каталогов зависит от платформы.",
                   "`ffcrate-pickers` возвращает типизированный результат системных диалогов, включая выбор фото и видео на мобильном хосте. Захват фото требует отдельного API камеры."),
        Comparison((("expo", "blob", "Expo Blob"), ("swm", "repo/software-mansion-labs/expo-blob-module", "expo-blob-module · SWM Labs")),
                   "Blob представляет двоичное содержимое с размером, MIME-типом, срезами и чтением потоком. Репозиторий Software Mansion Labs показывает эксперимент с нативным модулем Blob.",
                   "Использовать двоичный источник для вложений, выгрузок и изображений. Для больших файлов читать порциями, а постоянное размещение отдавать файловому адаптеру."),
        Comparison((("expo", "asset", "Expo Asset"), ("expo", "image", "Expo Image")),
                   "Asset загружает и кеширует поставляемые или удалённые ресурсы. Image добавляет политики кеша для картинок на диске и в памяти. Содержимое кеша можно получить заново.",
                   "`ffcrate-assets` материализует локальные и удалённые ресурсы. Feature `cache` подключает к `Image` отдельную группу дискового кеша и бюджет декодированных кадров."),
        Comparison((("expo", "media-library", "Expo MediaLibrary"), ("expo", "media-library-legacy", "MediaLibrary (legacy)")),
                   "Доступ к системной медиатеке, фото, видео и альбомам с разрешениями ОС. Legacy предоставляет прежний интерфейс к тем же данным.",
                   "`ffcrate-media-library` работает с альбомами приложения, Apple Photos и Android MediaStore. Доступ к системным альбомам зависит от разрешений ОС."),
        Comparison((("flutter", "sdk/package-web", "package:web"), ("flutter", "sdk/dart-html", "dart:html")),
                   "Интерфейсы браузера. `package:web` предоставляет актуальные привязки для JS и Wasm, `dart:html` — прежний API, включая Web Storage.",
                   "Браузерный хост хранит кеш файлов в IndexedDB. Нативные `ffcrate-files` и `ffcrate-storage` работают с файловой системой ОС."),
    )),
)


STORAGE_MODULES = (
    ("ffcrate-storage", "storage", "Настройки и небольшие записи",
     "Типизированный KV на mmap с журналом, CRC, подписками, пакетными изменениями и компактными резервными копиями. `Store` держит эксклюзивную блокировку. `SharedStore` открывает свежий снимок под блокировкой для каждой операции между процессами."),
    ("ffcrate-files", "files", "Файлы и системные пути",
     "Объекты `File`, `Directory` и `Paths`. Потоки, смещения, локальные URI, метаданные, копирование и атомарная замена. Мобильный хост предоставляет свои каталоги приложения."),
    ("ffcrate-secrets", "secrets", "Защищённые секреты",
     "Keychain на Apple, Credential Manager на Windows и Android Keystore в Android-хосте. При настройке защиты проверяйте поддерживаемые политики платформы."),
    ("ffcrate-local-auth", "local-auth", "Windows Hello, Touch ID, Face ID и Android",
     "Проверка доступности и асинхронный запрос присутствия пользователя. Для Windows Hello действует политика владельца устройства, которая допускает системный PIN."),
    ("ffcrate-db", "db", "Составные запросы SQLite",
     "Стройте выборки и запись из типизированных выражений Rust. Драйвер выполняет запросы в системной SQLite и поддерживает транзакции и нумерованные миграции. [Руководство по запросам](/guides/sqlite-queries/)"),
    ("ffcrate-assets", "assets", "Локальные и удалённые ресурсы",
     "Ресурсы из файлов, байтов в сборке и HTTPS. `materialize` готовит файл с лимитом, после успеха заменяет назначение. В нативных хостах HTTPS обслуживают системные API."),
    ("ffcrate-cache", "cache", "Кеш файлов и фотографий",
     "Группы, отдельные каталоги, лимиты отдельных объектов, группы и всего кеша. Счётчики берутся из индекса. LRU учитывает обращение к файлу. В браузерном хосте группы хранятся в IndexedDB."),
    ("ffcrate-pickers", "", "Документы, фото и видео",
     "Выбор документов через системные диалоги. Фото на iOS открываются в PHPicker, на Android в системном Photo Picker с переходом к выбору файлов при необходимости. Desktop фильтрует файлы средствами платформы."),
    ("ffcrate-media-library", "media-library", "Медиатека и альбомы",
     "Каталоги приложения с альбомами и страницами. Apple Photos и Android MediaStore поддерживают запрос доступа, списки ресурсов, сохранение и экспорт."),
)

CACHE_EXAMPLE = '''use ffcrate::{assets::images, cache::{GroupConfig, Limits}};

fn configure_cache() -> std::io::Result<()> {
    let paths = ffcrate::files::Paths::desktop("example.project.workspace")?;
    let mut settings = images::Settings::new(paths.cache.path().join("assets"));
    settings.disk.groups[0].limits = Limits {
        max_item_bytes: Some(8 * 1024 * 1024),
        max_total_bytes: Some(192 * 1024 * 1024),
    };
    settings.disk = settings.disk.max_total_bytes(256 * 1024 * 1024)
        .group(GroupConfig::new("reports", Limits::default())
            .directory(paths.cache.path().join("report-cache")));
    settings.decoded.max_total_bytes = Some(48 * 1024 * 1024);
    images::configure(settings)?;
    Ok(())
}
'''
