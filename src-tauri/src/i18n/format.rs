//! Números e horas no formato do idioma em uso (CAP-app-i18n-format): a etiqueta do arquivo de
//! idioma decide as convenções (`pt-BR`: `3,9` e `14:05`; `en`, convenção en-US: `3.9` e `2:05 PM`).
//! As regras vêm do Windows para a etiqueta pedida (`GetLocaleInfoEx`/`GetTimeFormatEx`, sem as
//! personalizações regionais do usuário), então um idioma acrescentado depois já sai certo. Mesmo
//! padrão de FFI sem crate nova de `windows_language.rs`.

use super::active;

/// `value` com `digits` casas no formato do idioma em uso: `3,9` (pt-BR), `3.9` (en).
pub fn decimal(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    let separator = decimal_separator(&active());
    if separator == "." { text } else { text.replacen('.', &separator, 1) }
}

/// GB de um limite: inteiro sem casa (`5`), senão uma casa (`4,5` / `4.5`).
pub fn threshold(value_gb: f64) -> String {
    if value_gb.fract() == 0.0 { format!("{value_gb:.0}") } else { decimal(value_gb, 1) }
}

/// Hora curta no formato do idioma em uso: `14:05`, `09:05` (pt-BR); `2:05 PM`, `9:05 AM` (en).
pub fn clock(hour: u16, minute: u16) -> String {
    short_time(&active(), hour, minute).unwrap_or_else(|| format!("{hour:02}:{minute:02}"))
}

#[cfg(windows)]
mod nls {
    /// Sem as personalizações do Painel de Controle: a etiqueta decide, não o perfil de quem usa.
    pub const LOCALE_NOUSEROVERRIDE: u32 = 0x8000_0000;
    pub const LOCALE_SDECIMAL: u32 = 0x0000_000E;
    pub const TIME_NOSECONDS: u32 = 0x0000_0002;

    #[repr(C)]
    pub struct SystemTime {
        pub year: u16,
        pub month: u16,
        pub day_of_week: u16,
        pub day: u16,
        pub hour: u16,
        pub minute: u16,
        pub second: u16,
        pub milliseconds: u16,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetLocaleInfoEx(locale: *const u16, kind: u32, data: *mut u16, length: i32) -> i32;
        pub fn GetTimeFormatEx(
            locale: *const u16,
            flags: u32,
            time: *const SystemTime,
            format: *const u16,
            text: *mut u16,
            length: i32,
        ) -> i32;
    }

    pub fn wide(tag: &str) -> Vec<u16> {
        tag.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// O texto que a chamada escreveu (sem o zero final), ou `None` quando ela falhou.
    pub fn read(buffer: &[u16], written: i32) -> Option<String> {
        let length = usize::try_from(written).ok().filter(|&n| n > 0)?;
        String::from_utf16(&buffer[..length - 1]).ok().filter(|text| !text.is_empty())
    }
}

#[cfg(windows)]
fn decimal_separator(tag: &str) -> String {
    let locale = nls::wide(tag);
    let mut buffer = [0u16; 8];
    // SAFETY: `locale` termina em zero e `buffer` tem o tamanho informado.
    let written = unsafe {
        nls::GetLocaleInfoEx(
            locale.as_ptr(),
            nls::LOCALE_SDECIMAL | nls::LOCALE_NOUSEROVERRIDE,
            buffer.as_mut_ptr(),
            buffer.len() as i32,
        )
    };
    nls::read(&buffer, written).unwrap_or_else(|| ".".to_string())
}

#[cfg(windows)]
fn short_time(tag: &str, hour: u16, minute: u16) -> Option<String> {
    let locale = nls::wide(tag);
    let time = nls::SystemTime { year: 2000, month: 1, day_of_week: 6, day: 1, hour, minute, second: 0, milliseconds: 0 };
    let mut buffer = [0u16; 32];
    // SAFETY: `locale` termina em zero, `time` é um SYSTEMTIME válido e `buffer` tem o tamanho informado.
    let written = unsafe {
        nls::GetTimeFormatEx(
            locale.as_ptr(),
            nls::TIME_NOSECONDS | nls::LOCALE_NOUSEROVERRIDE,
            &time,
            std::ptr::null(),
            buffer.as_mut_ptr(),
            buffer.len() as i32,
        )
    };
    nls::read(&buffer, written)
}

/// Fora do Windows (só compila): português com vírgula e 24 h, o resto como en-US.
#[cfg(not(windows))]
fn decimal_separator(tag: &str) -> String {
    if super::primary(tag).eq_ignore_ascii_case("pt") { ",".to_string() } else { ".".to_string() }
}

#[cfg(not(windows))]
fn short_time(tag: &str, hour: u16, minute: u16) -> Option<String> {
    if super::primary(tag).eq_ignore_ascii_case("pt") {
        return Some(format!("{hour:02}:{minute:02}"));
    }
    let (h12, suffix) = match hour {
        0 => (12, "AM"),
        1..=11 => (hour, "AM"),
        12 => (12, "PM"),
        _ => (hour - 12, "PM"),
    };
    Some(format!("{h12}:{minute:02} {suffix}"))
}
