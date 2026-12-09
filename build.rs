fn main() {
    // Тёмный вариант стиля fluent, чтобы std-виджеты (LineEdit, TextEdit,
    // ScrollView) совпадали с палитрой приложения из ui/app.slint.
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/app.slint", config)
        .expect("Не удалось скомпилировать Slint-интерфейс");
}
