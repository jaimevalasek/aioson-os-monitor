//! Idioma de exibição do Windows (RULE-app-i18n-01): o primeiro idioma de interface preferido do
//! usuário (`GetUserPreferredUILanguages`), nunca o formato regional nem o idioma do WebView2.
//! Mesmo padrão de FFI sem crate nova de `elevated.rs`.

/// A etiqueta do idioma de exibição (ex.: `pt-BR`, `en-US`), ou `None` se o Windows não respondeu.
#[cfg(windows)]
pub fn display_language() -> Option<String> {
    const MUI_LANGUAGE_NAME: u32 = 0x8;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserPreferredUILanguages(flags: u32, count: *mut u32, buffer: *mut u16, length: *mut u32) -> i32;
    }

    let mut count = 0u32;
    let mut length = 0u32;
    // Primeira chamada: só o tamanho da lista (texto múltiplo terminado por dois zeros).
    let ok = unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, std::ptr::null_mut(), &mut length) };
    if ok == 0 || length == 0 {
        return None;
    }
    let mut buffer = vec![0u16; length as usize];
    let ok = unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buffer.as_mut_ptr(), &mut length) };
    if ok == 0 {
        return None;
    }
    let first = buffer.split(|&unit| unit == 0).next()?;
    String::from_utf16(first).ok().filter(|tag| !tag.is_empty())
}

#[cfg(not(windows))]
pub fn display_language() -> Option<String> {
    None
}
