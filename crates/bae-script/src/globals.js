// The functions AE's scripts have without an object (AE 26.2.1): the lines of the Info panel, times
// as the project writes them, a random number.
(function (g) {
  "use strict";
  var H = __lib.host;
  function unable(name, why) {
    throw new Error("After Effects error: Unable to call \u201c" + name + "\u201d because " + why);
  }
  function takes(name, args, least, most) {
    if (args.length >= least && args.length <= most) return;
    unable(name, "the call requires " + (least < most ? "between " + least + " and " + most + " parameters." :
      least + (least === 1 ? " parameter." : " parameters.")));
  }
  function number(name, place, v) {
    var n = Number(v);
    if (isNaN(n)) unable(name, "of parameter " + place + ". " + v + " is not a number.");
    return n;
  }

  // The Info panel: `write` goes on in the last line, `writeLn` ends it.
  var lines = [""];
  function tell(text, ends) {
    lines[lines.length - 1] += text;
    if (ends) lines.push("");
    lines = lines.slice(-6);
    var shown = lines[lines.length - 1] === "" ? lines.slice(0, -1) : lines;
    H("log", { text: text, info: shown.slice(-4).join("\n") });
  }
  g.write = function (text) { takes("write", arguments, 1, 1); tell(String(text), false); };
  g.writeLn = function (text) { takes("writeLn", arguments, 1, 1); tell(String(text), true); };
  g.clearOutput = function () { lines = [""]; H("clearOutput"); };

  g.generateRandomNumber = function () { return Math.random(); };

  // Less than this of a frame is none.
  var NEAR = 1e-4;
  var FRAMES = 2013, FILM_16 = 2412;
  function pad(n, width) { n = String(n); while (n.length < width) n = "0" + n; return n; }
  function perFoot(project) { return project.feetFramesFilmType === FILM_16 ? 40 : 16; }
  function rate(name, v) {
    var fps = number(name, 2, v);
    if (!(fps >= 1 && fps <= 999)) unable(name, "of parameter 2. Value " + v + " out of range 1 to 999.");
    return fps;
  }

  // A time in the project's Time Display Style (never drop-frame). A duration counts the frame it
  // ends in, and does not begin at the project's Frame Count.
  g.timeToCurrentFormat = function (time, frameRate, isDuration) {
    var name = "timeToCurrentFormat";
    takes(name, arguments, 2, 3);
    var project = g.app.project, x = number(name, 1, time), fps = rate(name, frameRate);
    x *= fps;
    var n = isDuration ? (x < 0 ? -1 : 1) * Math.ceil(Math.abs(x) - NEAR) : Math.floor(x + NEAR);
    if (project.timeDisplayType === FRAMES && !isDuration) n += project.displayStartFrame;
    var minus = n < 0 ? "-" : "";
    n = Math.abs(n);
    if (project.timeDisplayType === FRAMES) {
      if (!project.framesUseFeetFrames) return minus + pad(n, minus ? 4 : 5);
      var foot = perFoot(project);
      return minus + pad(Math.floor(n / foot), 4) + "+" + pad(n % foot, 2);
    }
    var second = Math.round(fps), s = Math.floor(n / second);
    return minus + pad(Math.floor(s / 3600), 2) + ":" + pad(Math.floor(s / 60) % 60, 2) + ":" + pad(s % 60, 2) +
      ":" + pad(n % second, Math.max(2, String(second - 1).length));
  };

  // And back, in seconds; "112" is 1:12, what is no time is 0.
  g.currentFormatToTime = function (text, frameRate, isDuration) {
    var name = "currentFormatToTime";
    takes(name, arguments, 2, 3);
    var project = g.app.project, fps = rate(name, frameRate), n;
    var said = /^\s*([+-]?)([\d:;.,]*)(?:\+(\d+))?/.exec(String(text)), sign = said[1] === "-" ? -1 : 1;
    if (project.timeDisplayType === FRAMES) {
      n = parseInt(said[2], 10) || 0;
      if (said[3] !== undefined && project.framesUseFeetFrames) n = n * perFoot(project) + Number(said[3]);
      n *= sign;
      if (!isDuration) n -= project.displayStartFrame;
      return n / fps;
    }
    var parts = said[2].split(/[:;.,]/);
    if (parts.length === 1) {
      var digits = parts[0];
      for (parts = []; digits; digits = digits.slice(0, -2)) parts.unshift(digits.slice(-2));
    }
    parts = parts.slice(-4).map(function (p) { return Number(p) || 0; });
    while (parts.length < 4) parts.unshift(0);
    n = ((parts[0] * 60 + parts[1]) * 60 + parts[2]) * Math.round(fps) + parts[3];
    return sign * n / fps;
  };
})(globalThis);
