use alloc::{
    format,
    string::{String, ToString},
};

use crate::{Date, DateTime, Node, Semantic, Time};

use super::PickerValue;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HourCycle {
    #[default]
    H24,
    H12,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DateStyle {
    #[default]
    Localized,
    Iso,
    DayMonthYear,
}

/// Formatting for picker labels and standalone temporal text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DateTimeFormat {
    pub(crate) date_style: DateStyle,
    pub(crate) cycle: HourCycle,
    pub(crate) seconds: bool,
    #[cfg(feature = "i18n")]
    locale: crate::i18n::Locale,
}

impl DateTimeFormat {
    pub const fn date_style(mut self, style: DateStyle) -> Self {
        self.date_style = style;
        self
    }
    pub const fn hour_cycle(mut self, cycle: HourCycle) -> Self {
        self.cycle = cycle;
        self
    }
    pub const fn seconds(mut self, show: bool) -> Self {
        self.seconds = show;
        self
    }

    #[cfg(feature = "i18n")]
    pub const fn locale(mut self, locale: crate::i18n::Locale) -> Self {
        self.locale = locale;
        self
    }

    pub fn date(self, date: Date) -> String {
        if self.date_style == DateStyle::Iso {
            return date.to_string();
        }
        if self.date_style == DateStyle::DayMonthYear {
            return self.digits(format!(
                "{:02}.{:02}.{:04}",
                date.day(),
                date.month(),
                date.year()
            ));
        }
        #[cfg(feature = "i18n")]
        return self.locale.date(date.into());
        #[cfg(not(feature = "i18n"))]
        format!("{}/{}/{}", date.month(), date.day(), date.year())
    }

    pub fn time(self, time: Time) -> String {
        let shown_hour = if self.cycle == HourCycle::H12 {
            (time.hour() + 11) % 12 + 1
        } else {
            time.hour()
        };
        let mut value = format!("{shown_hour:02}:{:02}", time.minute());
        if self.seconds {
            use core::fmt::Write;
            write!(value, ":{:02}", time.second()).unwrap();
        }
        let mut value = self.digits(value);
        if self.cycle == HourCycle::H12 {
            value.push(' ');
            value.push_str(self.period(time));
        }
        value
    }

    pub fn date_time(self, value: DateTime) -> String {
        format!("{} · {}", self.date(value.date), self.time(value.time))
    }

    pub(super) fn value<T: PickerValue>(self, value: T) -> String {
        match (value.date(), value.time()) {
            (Some(date), Some(time)) => self.date_time(DateTime::new(date, time)),
            (Some(date), None) => self.date(date),
            (None, Some(time)) => self.time(time),
            (None, None) => String::new(),
        }
    }

    pub(super) fn digits(self, value: String) -> String {
        #[cfg(feature = "i18n")]
        if self.locale == crate::i18n::Locale::Ar {
            return value
                .chars()
                .map(|digit| {
                    if digit.is_ascii_digit() {
                        char::from_u32(0x660 + u32::from(digit) - u32::from('0')).unwrap()
                    } else {
                        digit
                    }
                })
                .collect();
        }
        value
    }

    pub(super) fn period(self, time: Time) -> &'static str {
        self.words().periods[usize::from(time.hour() >= 12)]
    }
    pub(super) fn label(self, caption: Caption) -> &'static str {
        self.words().captions[caption as usize]
    }

    pub(super) fn date_input_hint(self) -> &'static str {
        if self.date_style == DateStyle::DayMonthYear {
            #[cfg(feature = "i18n")]
            if self.locale == crate::i18n::Locale::Ru {
                return "ДД.ММ.ГГГГ";
            }
            "DD.MM.YYYY"
        } else {
            self.label(Caption::DateHint)
        }
    }

    pub(super) fn words(self) -> &'static Words {
        #[cfg(feature = "i18n")]
        {
            use crate::i18n::Locale;
            match self.locale {
                Locale::En => &EN,
                Locale::Ru => &RU,
                Locale::ZhHans => &ZH,
                Locale::De => &DE,
                Locale::Es => &ES,
                Locale::Ar => &AR,
                Locale::He => &HE,
            }
        }
        #[cfg(not(feature = "i18n"))]
        &EN
    }

    pub(super) fn direction(self, node: Node) -> Node {
        #[cfg(feature = "i18n")]
        return node.reading_direction(self.locale.direction());
        #[cfg(not(feature = "i18n"))]
        node
    }
}

/// Render a typed value with machine-readable time markup on the web.
pub struct TemporalText<T>(T, DateTimeFormat);

pub type DateText = TemporalText<Date>;
pub type TimeText = TemporalText<Time>;
pub type DateTimeText = TemporalText<DateTime>;

impl<T: PickerValue> TemporalText<T> {
    pub fn new(value: T) -> Self {
        Self(value, DateTimeFormat::default())
    }
    pub fn format(mut self, format: DateTimeFormat) -> Self {
        self.1 = format;
        self
    }
}

impl<T: PickerValue> From<TemporalText<T>> for Node {
    fn from(TemporalText(value, format): TemporalText<T>) -> Self {
        format.direction(
            Node::label()
                .text(format.value(value))
                .semantic(Semantic::Temporal {
                    date: value.date(),
                    time: value.time(),
                }),
        )
    }
}

#[derive(Clone, Copy)]
pub(super) enum Caption {
    PreviousMonth,
    NextMonth,
    Today,
    Date,
    Time,
    Hours,
    Minutes,
    Seconds,
    Decrease,
    Increase,
    DateHint,
    TimeHint,
    SecondsHint,
    Invalid,
    OutOfRange,
    Apply,
    Cancel,
    RangeStart,
    RangeEnd,
    RangeOrder,
}

pub(super) struct Words {
    pub(super) months: [&'static str; 12],
    pub(super) weekdays: [&'static str; 7],
    pub(super) short_weekdays: [&'static str; 7],
    periods: [&'static str; 2],
    captions: [&'static str; 20],
}

const EN: Words = Words {
    months: [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ],
    weekdays: [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
        "Sunday",
    ],
    short_weekdays: ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"],
    periods: ["AM", "PM"],
    captions: [
        "Previous month",
        "Next month",
        "Today",
        "Date",
        "Time",
        "Hours",
        "Minutes",
        "Seconds",
        "Decrease",
        "Increase",
        "YYYY-MM-DD",
        "HH:MM in 24-hour time",
        "HH:MM:SS in 24-hour time",
        "Enter a valid value.",
        "Choose an available value.",
        "Apply",
        "Cancel",
        "Start",
        "End",
        "The end must be on or after the start.",
    ],
};

#[cfg(feature = "i18n")]
const RU: Words = Words {
    months: [
        "Январь",
        "Февраль",
        "Март",
        "Апрель",
        "Май",
        "Июнь",
        "Июль",
        "Август",
        "Сентябрь",
        "Октябрь",
        "Ноябрь",
        "Декабрь",
    ],
    weekdays: [
        "Понедельник",
        "Вторник",
        "Среда",
        "Четверг",
        "Пятница",
        "Суббота",
        "Воскресенье",
    ],
    short_weekdays: ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"],
    periods: ["AM", "PM"],
    captions: [
        "Предыдущий месяц",
        "Следующий месяц",
        "Сегодня",
        "Дата",
        "Время",
        "Часы",
        "Минуты",
        "Секунды",
        "Уменьшить",
        "Увеличить",
        "ГГГГ-ММ-ДД",
        "ЧЧ:ММ в 24-часовом формате",
        "ЧЧ:ММ:СС в 24-часовом формате",
        "Введите корректное значение.",
        "Выберите доступное значение.",
        "Применить",
        "Отмена",
        "Начало",
        "Конец",
        "Конец интервала должен быть не раньше начала.",
    ],
};

#[cfg(feature = "i18n")]
const ZH: Words = Words {
    months: [
        "一月",
        "二月",
        "三月",
        "四月",
        "五月",
        "六月",
        "七月",
        "八月",
        "九月",
        "十月",
        "十一月",
        "十二月",
    ],
    weekdays: [
        "星期一",
        "星期二",
        "星期三",
        "星期四",
        "星期五",
        "星期六",
        "星期日",
    ],
    short_weekdays: ["一", "二", "三", "四", "五", "六", "日"],
    periods: ["上午", "下午"],
    captions: [
        "上个月",
        "下个月",
        "今天",
        "日期",
        "时间",
        "小时",
        "分钟",
        "秒",
        "减少",
        "增加",
        "年-月-日",
        "HH:MM（24小时制）",
        "HH:MM:SS（24小时制）",
        "请输入有效值。",
        "请选择可用值。",
        "应用",
        "取消",
        "开始",
        "结束",
        "结束时间不能早于开始时间。",
    ],
};

#[cfg(feature = "i18n")]
const DE: Words = Words {
    months: [
        "Januar",
        "Februar",
        "März",
        "April",
        "Mai",
        "Juni",
        "Juli",
        "August",
        "September",
        "Oktober",
        "November",
        "Dezember",
    ],
    weekdays: [
        "Montag",
        "Dienstag",
        "Mittwoch",
        "Donnerstag",
        "Freitag",
        "Samstag",
        "Sonntag",
    ],
    short_weekdays: ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"],
    periods: ["AM", "PM"],
    captions: [
        "Vorheriger Monat",
        "Nächster Monat",
        "Heute",
        "Datum",
        "Uhrzeit",
        "Stunden",
        "Minuten",
        "Sekunden",
        "Verringern",
        "Erhöhen",
        "JJJJ-MM-TT",
        "HH:MM im 24-Stunden-Format",
        "HH:MM:SS im 24-Stunden-Format",
        "Geben Sie einen gültigen Wert ein.",
        "Wählen Sie einen verfügbaren Wert.",
        "Übernehmen",
        "Abbrechen",
        "Beginn",
        "Ende",
        "Das Ende darf nicht vor dem Beginn liegen.",
    ],
};

#[cfg(feature = "i18n")]
const ES: Words = Words {
    months: [
        "Enero",
        "Febrero",
        "Marzo",
        "Abril",
        "Mayo",
        "Junio",
        "Julio",
        "Agosto",
        "Septiembre",
        "Octubre",
        "Noviembre",
        "Diciembre",
    ],
    weekdays: [
        "Lunes",
        "Martes",
        "Miércoles",
        "Jueves",
        "Viernes",
        "Sábado",
        "Domingo",
    ],
    short_weekdays: ["Lu", "Ma", "Mi", "Ju", "Vi", "Sá", "Do"],
    periods: ["a. m.", "p. m."],
    captions: [
        "Mes anterior",
        "Mes siguiente",
        "Hoy",
        "Fecha",
        "Hora",
        "Horas",
        "Minutos",
        "Segundos",
        "Reducir",
        "Aumentar",
        "AAAA-MM-DD",
        "HH:MM en formato de 24 horas",
        "HH:MM:SS en formato de 24 horas",
        "Introduce un valor válido.",
        "Elige un valor disponible.",
        "Aplicar",
        "Cancelar",
        "Inicio",
        "Fin",
        "El fin debe ser igual o posterior al inicio.",
    ],
};

#[cfg(feature = "i18n")]
const AR: Words = Words {
    months: [
        "يناير",
        "فبراير",
        "مارس",
        "أبريل",
        "مايو",
        "يونيو",
        "يوليو",
        "أغسطس",
        "سبتمبر",
        "أكتوبر",
        "نوفمبر",
        "ديسمبر",
    ],
    weekdays: [
        "الاثنين",
        "الثلاثاء",
        "الأربعاء",
        "الخميس",
        "الجمعة",
        "السبت",
        "الأحد",
    ],
    short_weekdays: ["اثن", "ثلا", "أرب", "خمي", "جمع", "سبت", "أحد"],
    periods: ["ص", "م"],
    captions: [
        "الشهر السابق",
        "الشهر التالي",
        "اليوم",
        "التاريخ",
        "الوقت",
        "الساعات",
        "الدقائق",
        "الثواني",
        "تقليل",
        "زيادة",
        "السنة-الشهر-اليوم",
        "HH:MM بنظام 24 ساعة",
        "HH:MM:SS بنظام 24 ساعة",
        "أدخل قيمة صحيحة.",
        "اختر قيمة متاحة.",
        "تطبيق",
        "إلغاء",
        "البداية",
        "النهاية",
        "يجب ألا تسبق النهاية البداية.",
    ],
};

#[cfg(feature = "i18n")]
const HE: Words = Words {
    months: [
        "ינואר",
        "פברואר",
        "מרץ",
        "אפריל",
        "מאי",
        "יוני",
        "יולי",
        "אוגוסט",
        "ספטמבר",
        "אוקטובר",
        "נובמבר",
        "דצמבר",
    ],
    weekdays: [
        "יום שני",
        "יום שלישי",
        "יום רביעי",
        "יום חמישי",
        "יום שישי",
        "שבת",
        "יום ראשון",
    ],
    short_weekdays: ["ב׳", "ג׳", "ד׳", "ה׳", "ו׳", "ש׳", "א׳"],
    periods: ["לפנה״צ", "אחה״צ"],
    captions: [
        "החודש הקודם",
        "החודש הבא",
        "היום",
        "תאריך",
        "שעה",
        "שעות",
        "דקות",
        "שניות",
        "הפחתה",
        "הגדלה",
        "שנה-חודש-יום",
        "HH:MM בפורמט 24 שעות",
        "HH:MM:SS בפורמט 24 שעות",
        "יש להזין ערך תקין.",
        "יש לבחור ערך זמין.",
        "החלה",
        "ביטול",
        "התחלה",
        "סיום",
        "שעת הסיום חייבת להיות בזמן ההתחלה או אחריו.",
    ],
};
