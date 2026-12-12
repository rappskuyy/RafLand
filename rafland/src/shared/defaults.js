// Default settings for rafLand. Shared by main and renderers (loaded as a plain script in renderers too).
(function (root) {
  const DEFAULTS = {
    // Dasar
    language: 'id',
    autostart: false,
    display: 'primary',          // primary | cursor
    updateNotify: true,
    tourDone: false,

    // Tampilan
    shape: 'dynamic',            // dynamic | notch
    idle: 'clock-battery',       // clock-battery | clock-robot | robot
    skin: 'kaca',                // klasik aurora kaca matcha senja neon sakura laut

    // Perilaku
    visibility: 'always',        // always | activity | hidden
    position: 'center',          // left | center | right
    wheel: true,
    middleHide: true,
    middleHideMinutes: 10,
    musicAutoShow: true,
    uniformHeight: true,
    dodge: 'auto',               // always-visible | auto
    dodgePill: 'clock-date',     // off | clock | clock-date

    // Robot
    eyeColor: '#60A5FA',
    accessory: 'none',           // none | glasses | cap | headphone
    eyeMotion: 'follow',         // relax | follow
    robotOnIdle: true,
    robotIdleSeconds: 30,
    batteryExpression: true,
    robotHolds: true,

    // Musik
    lyricOffset: 0,              // seconds, + = earlier
    lyricsOnline: true,

    // Hari ini / cuaca
    city: 'Bogor',
    lat: -6.5971,
    lon: 106.806,
    weatherOnline: true,

    // AI coding
    aiClaude: false,
    aiGemini: false,

    // Fitur
    eyeInterval: 20,             // 0 = mati
    eyeAlarm: true,
    waterTarget: 2,
    waterStart: 480,
    waterEnd: 1320,
    waterEvery: 60,
    waterSound: true,
    waterOn: true,
    wallpaperSource: 'rafland',  // rafland | folder | bing
    wallpaperFolder: ''
  };
  if (typeof module !== 'undefined') module.exports = DEFAULTS; else root.RAF_DEFAULTS = DEFAULTS;
})(this);
