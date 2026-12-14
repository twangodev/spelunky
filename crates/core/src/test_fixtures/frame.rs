macro_rules! frame {
    ($($field:ident),+ $(,)?) => {
        $crate::InputFrame { $($field: true,)+ ..Default::default() }
    };
}
