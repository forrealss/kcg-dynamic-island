// Dijalankan osascript selama KCG Notch hidup; lihat media.rs. Setiap perubahan lagu ditulis sebagai satu baris JSON:
// {"track": {...}} atau {"track": null}, lalu {"art": "..."} bila pemutarnya menyertakan sampulnya.
ObjC.import('Foundation')
ObjC.import('stdlib')
ObjC.bindFunction('getppid', ['int', []])

const parent = $.getppid()
const out = $.NSFileHandle.fileHandleWithStandardOutput
const put = (line) => out.writeData($(JSON.stringify(line) + '\n').dataUsingEncoding(4)) // 4: UTF-8
if (!$.NSBundle.bundleWithPath('/System/Library/PrivateFrameworks/MediaRemote.framework').load) $.exit(3)
const Now = $.NSClassFromString('MRNowPlayingRequest')
let told = '', drawn = ''

function look() {
  if ($.getppid() !== parent) $.exit(0) // KCG Notch-nya sudah tidak ada.
  let track = null, art = null
  try {
    const item = Now.localNowPlayingItem, info = item.nowPlayingInfo
    const raw = (key) => info.valueForKey('kMRMediaRemoteNowPlayingInfo' + key)
    const of = (key) => raw(key).js
    if (of('Title')) {
      // Di Mac Intel, jawaban ya dan tidak bisa datang sebagai angka.
      const client = Now.localNowPlayingPlayerPath.client, at = raw('Timestamp'), on = Now.localIsPlaying
      track = {
        app: client.displayName.js, id: client.bundleIdentifier.js, title: of('Title'), artist: of('Artist'), album: of('Album'),
        length: of('Duration'), position: of('ElapsedTime'), at: at.isNil() ? null : at.timeIntervalSince1970, rate: of('PlaybackRate'),
        playing: on === undefined ? null : Boolean(on),
      }
      art = raw('ArtworkData')
      if (art.isNil()) art = item.artworkData || art
    }
  } catch (e) {} // Tidak ada yang sedang diputar.
  const line = JSON.stringify({ track })
  if (line !== told) {
    told = line
    put({ track })
  }
  const id = track && art && !art.isNil() ? [track.title, track.artist, track.album, art.length].join('|') : ''
  if (id && id !== drawn) put({ art: art.base64EncodedStringWithOptions(0).js })
  drawn = id
}

// Kabar dari MediaRemote, dan pemeriksaan tiap lima detik untuk kabar yang terlewat dan KCG Notch yang sudah berhenti.
function follow() {
  ObjC.registerSubclass({ name: 'HanzDeckTelinga', methods: { 'ada:': { types: ['void', ['id']], implementation: function (_) { look() } } } })
  const ear = $.HanzDeckTelinga.alloc.init
  for (const what of ['InfoDidChange', 'ApplicationDidChange', 'ApplicationIsPlayingDidChange']) {
    $.NSNotificationCenter.defaultCenter.addObserverSelectorNameObject(ear, 'ada:', 'kMRMediaRemoteNowPlaying' + what + 'Notification', $())
  }
  ObjC.bindFunction('MRMediaRemoteRegisterForNowPlayingNotifications', ['void', ['id']])
  $.MRMediaRemoteRegisterForNowPlayingNotifications($.NSOperationQueue.mainQueue.underlyingQueue)
  $.NSTimer.scheduledTimerWithTimeIntervalTargetSelectorUserInfoRepeats(5, ear, 'ada:', $(), true)
  $.NSRunLoop.mainRunLoop.run
}

look()
try { follow() } catch (e) {}
// Hanya sampai di sini bila kabarnya tidak bisa diikuti.
while (true) {
  $.NSThread.sleepForTimeInterval(3)
  look()
}
