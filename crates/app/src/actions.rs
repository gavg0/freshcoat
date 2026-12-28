use gpui::actions;

actions!(
    freshcoat,
    [
        About,
        LookForUpdates,
        ToggleSettings,
        HideFreshcoat,
        HideOthers,
        ShowAll,
        /// The window goes, the pictures go on.
        Quit,
        QuitCompletely,
        NewByStyle,
        NewEmpty,
        Import,
        ExportAll,
        CloseWindow,
        Back,
        CheckAgain,
        Skip,
        /// The same from the menu bar, which only has it while there is something to skip.
        SkipOnce,
        FullScreen,
        Minimize,
        Zoom,
        ShowWindow,
        GoHome,
        GoLibrary,
        GoShuffle,
        GoStudio,
        GoPictures,
        GoPhotos,
        GoScreens,
        Introduce,
    ]
);
