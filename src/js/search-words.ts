/* Les mots des gens, pour la recherche des Réglages : ce qu'on dit quand on ne sait pas comment Vesper appelle la chose.
   Une ligne par langue, dans l'ordre de LANGS. Le nom et l'aide du réglage comptent déjà : ne pas les répéter ici.
   En japonais et en chinois, chaque mot est cherché tel quel dans la phrase : le plus court qui reste clair. */
const LANGS = ['fr', 'en', 'es', 'de', 'it', 'pt', 'ru', 'ja', 'zh'];

const WORDS: Record<string, string[]> = {
  /* Général */
  'page-notifications': [
    'alerte, popup, bulle, déranger, dérange',
    'alert, popup, bubble, disturb, annoying',
    'alerta, aviso, ventana emergente, molestar, molestan',
    'Hinweis, Meldung, Popup, stören',
    'avviso, popup, disturbare, disturbano',
    'alerta, aviso, popup, incomodar, incomodam',
    'оповещение, уведомления, всплывающее, мешают, отвлекают',
    '通知, お知らせ, ポップアップ, 邪魔',
    '通知, 提醒, 弹窗, 打扰'
  ],
  'page-services': [
    'compte, connecter, relier, connexion, succès, trophées',
    'account, connect, link, login, sign in, achievements, trophies',
    'cuenta, conectar, vincular, iniciar sesión, logros, trofeos',
    'Konto, verbinden, verknüpfen, anmelden, Erfolge, Trophäen',
    'account, collegare, connettere, accedere, obiettivi, trofei',
    'conta, conectar, vincular, entrar, conquistas, troféus',
    'аккаунт, учётная запись, подключить, связать, войти, достижения, трофеи',
    'アカウント, 接続, 連携, ログイン, 実績, トロフィー',
    '账号, 帐号, 账户, 连接, 绑定, 登录, 成就, 奖杯'
  ],
  usage_mode: [
    'Steam Deck, ROG Ally, Legion Go, portable, télé, moniteur, canapé',
    'Steam Deck, ROG Ally, Legion Go, handheld, TV, monitor, couch',
    'Steam Deck, ROG Ally, Legion Go, portátil, tele, televisor, monitor, sofá',
    'Steam Deck, ROG Ally, Legion Go, Handheld, Fernseher, Monitor, Sofa',
    'Steam Deck, ROG Ally, Legion Go, portatile, televisione, monitor, divano',
    'Steam Deck, ROG Ally, Legion Go, portátil, televisão, monitor, sofá',
    'Steam Deck, ROG Ally, Legion Go, портативная, телевизор, монитор, диван',
    'Steam Deck, ROG Ally, Legion Go, 携帯, テレビ, モニター, ソファ',
    'Steam Deck, ROG Ally, Legion Go, 掌机, 电视, 显示器, 沙发'
  ],
  app_update: [
    'mettre à jour, dernière version, nouvelle version, actualiser Vesper',
    'update, latest version, new version, upgrade',
    'actualizar, última versión, nueva versión',
    'aktualisieren, Update, neueste Version, neue Version',
    'aggiornare, ultima versione, nuova versione',
    'atualizar, última versão, nova versão',
    'обновить, обновление, последняя версия, новая версия',
    'アップデート, 更新, 最新, バージョン',
    '更新, 升级, 最新版, 新版本'
  ],
  language: [
    'français, anglais, traduire, traduction, changer de langue',
    'French, English, translate, translation',
    'español, inglés, traducir, traducción',
    'Deutsch, Englisch, übersetzen, Übersetzung',
    'italiano, inglese, tradurre, traduzione',
    'português, inglês, traduzir, tradução',
    'русский, английский, перевести, перевод',
    '日本語, 英語, 言語, 翻訳',
    '中文, 英文, 英语, 语言, 翻译'
  ],
  fullscreen: [
    'fenêtre, fenêtré, bordure, réduire la fenêtre',
    'window, windowed, border, minimize',
    'ventana, modo ventana, borde',
    'Fenster, Fenstermodus, Vollbild, Rand',
    'finestra, modalità finestra, schermo intero',
    'janela, modo janela, tela cheia',
    'окно, оконный, полный экран, развернуть',
    'ウィンドウ, 全画面, フルスクリーン',
    '窗口, 全屏, 最大化'
  ],
  'page-backup': [
    'sauvegarder, transférer, nouveau PC, copier, restaurer',
    'back up, transfer, new PC, copy, restore',
    'guardar, transferir, PC nuevo, copiar, restaurar',
    'sichern, übertragen, neuer PC, kopieren, wiederherstellen',
    'salvare, trasferire, nuovo PC, copiare, ripristinare',
    'salvar, transferir, PC novo, copiar, restaurar',
    'сохранить, перенести, новый компьютер, копия, восстановить',
    'バックアップ, 保存, 移行, 新しいPC, 復元',
    '备份, 保存, 迁移, 新电脑, 恢复'
  ],
  'page-pro': [
    'clé, licence, acheter, payer, activer, version payante',
    'key, license, buy, purchase, pay, activate, paid',
    'clave, licencia, comprar, pagar, activar',
    'Schlüssel, Lizenz, kaufen, bezahlen, aktivieren',
    'chiave, licenza, comprare, acquistare, pagare, attivare',
    'chave, licença, comprar, pagar, ativar',
    'ключ, лицензия, купить, оплатить, активировать',
    'ライセンス, キー, 購入, 買う, 有料, 有効化',
    '密钥, 许可证, 购买, 付费, 激活'
  ],

  /* Allumage et veille */
  power_on: [
    'démarrer avec Windows, démarrage automatique, lancer tout seul, ouvrir au démarrage, comme une console',
    'start with Windows, startup, autostart, launch automatically, boot, like a console',
    'iniciar con Windows, inicio automático, arrancar solo, encender, como una consola',
    'mit Windows starten, Autostart, automatisch starten, hochfahren, wie eine Konsole',
    'avviare con Windows, avvio automatico, si avvia da solo, accendo il PC, accensione, come una console',
    'iniciar com o Windows, início automático, abrir sozinho, ligar, como um console',
    'запускать вместе с Windows, автозапуск, автоматически, включение, как консоль',
    '起動時, 自動起動, 自動で起動, 自動的に起動, スタートアップ, 電源',
    '开机, 自启动, 自动启动, 自动打开, 随Windows启动'
  ],
  sign_in: [
    'code PIN, mot de passe, session, verrouillage, écran de connexion',
    'PIN, password, login, lock screen, session',
    'PIN, contraseña, sesión, pantalla de bloqueo',
    'PIN, Passwort, Kennwort, Anmeldung, Sperrbildschirm',
    'PIN, password, accesso, schermata di blocco',
    'PIN, senha, sessão, tela de bloqueio',
    'PIN, пароль, вход, экран блокировки',
    'PIN, パスワード, 暗証番号, サインイン, ロック画面',
    'PIN, 密码, 登录, 锁屏'
  ],
  wake_password: [
    'réveil, sortie de veille, mot de passe au réveil',
    'wake, waking, password after sleep',
    'reactivar, despertar, contraseña al volver',
    'aufwachen, Ruhezustand, Passwort nach Standby',
    'riattivazione, risveglio, password al risveglio',
    'reativar, acordar, senha ao voltar',
    'пробуждение, пароль после сна',
    'スリープ解除, 復帰',
    '唤醒, 睡眠后'
  ],
  idle_sleep: [
    'veille, dormir, éteindre tout seul, économie d’énergie, électricité, inactif, inactivité',
    'sleep, standby, turn off by itself, power saving, electricity, idle, inactive',
    'suspender, reposo, dormir, apagar solo, ahorro de energía, inactivo',
    'Standby, Energiesparmodus, schlafen, automatisch ausschalten, Strom sparen, inaktiv',
    'sospensione, standby, dormire, spegnersi da solo, risparmio energetico, inattivo',
    'suspender, suspensão, dormir, desligar sozinho, economia de energia, inativo',
    'сон, спящий режим, засыпает, выключается сам, экономия энергии, бездействие',
    'スリープ, 眠る, 自動で切, 省電力, 節電, 放置',
    '睡眠, 休眠, 待机, 自动关机, 省电, 闲置'
  ],

  /* Télé et image */
  'page-picture': [
    'qualité d’image, définition',
    'picture quality, image quality, display mode',
    'calidad de imagen, definición',
    'Bildqualität, Auflösung',
    'qualità dell’immagine, definizione',
    'qualidade de imagem, definição',
    'качество изображения, картинка',
    '画質',
    '画质'
  ],
  resolution: [
    '4K, 1080p, 1440p, flou, floue, pixels, pixelisé, net, netteté, rame, ramer, lent, saccade, fluidité, performances',
    '4K, 1080p, 1440p, blurry, blur, pixelated, pixels, sharp, sharpness, lag, laggy, slow, choppy, stutter, performance',
    '4K, 1080p, 1440p, borroso, borrosa, píxeles, pixelado, nitidez, lento, tirones, rendimiento',
    '4K, 1080p, 1440p, unscharf, verschwommen, Pixel, pixelig, Schärfe, ruckelt, langsam, Leistung',
    '4K, 1080p, 1440p, sfocato, sfocata, pixel, sgranato, nitidezza, lento, scatti, prestazioni',
    '4K, 1080p, 1440p, embaçado, borrado, borrada, pixels, nitidez, lento, travando, desempenho',
    '4K, 1080p, 1440p, размыто, размытое, пиксели, чёткость, тормозит, лагает, медленно, производительность',
    '4K, 1080p, 1440p, ぼやけ, ピクセル, 鮮明, くっきり, 重い, カクカク, カクつ, 遅い, 解像度',
    '4K, 1080p, 1440p, 模糊, 像素, 清晰, 卡顿, 很卡, 慢, 性能, 分辨率'
  ],
  refresh_hz: [
    'hertz, Hz, fps, images par seconde, 60, 120, 144, fluide, fluidité, saccade, rafraîchissement',
    'hertz, Hz, fps, frame rate, frames per second, 60, 120, 144, smooth, stutter, refresh',
    'hercios, Hz, fps, fotogramas, imágenes por segundo, 60, 120, 144, fluido, fluidez, tirones, refresco',
    'Hertz, Hz, fps, Bilder pro Sekunde, 60, 120, 144, flüssig, ruckelt, Bildwiederholrate',
    'hertz, Hz, fps, fotogrammi, 60, 120, 144, fluido, fluidità, scatti, aggiornamento schermo',
    'hertz, Hz, fps, quadros por segundo, 60, 120, 144, fluido, fluidez, travando, atualização da tela',
    'герц, Гц, fps, кадров в секунду, 60, 120, 144, плавно, плавность, рывки, частота обновления',
    'ヘルツ, Hz, fps, フレームレート, 60, 120, 144, なめらか, 滑らか, カクカク, リフレッシュレート',
    '赫兹, Hz, fps, 帧率, 帧数, 60, 120, 144, 流畅, 卡顿, 刷新率'
  ],
  hdr_mode: [
    'couleurs délavées, fade, fades, terne, pâle, luminosité, contraste de la télé, Dolby Vision',
    'washed out, faded, dull, pale, brightness, vivid, Dolby Vision',
    'colores lavados, apagados, pálido, brillo, Dolby Vision',
    'ausgewaschen, blass, matte Farben, Helligkeit, Dolby Vision',
    'colori slavati, sbiaditi, spenti, pallido, luminosità, Dolby Vision',
    'cores lavadas, desbotadas, pálido, brilho, Dolby Vision',
    'блёклые, выцветшие, тусклые, бледные, яркость, Dolby Vision',
    '白っぽい, 色が薄い, くすん, 明るさ, 輝度',
    '发白, 泛白, 褪色, 暗淡, 亮度'
  ],
  dpi_scale: [
    'mise à l’échelle, zoom, DPI, texte Windows trop petit, bureau illisible',
    'scaling, zoom, DPI, Windows text too small, desktop unreadable',
    'escala, zoom, DPI, texto de Windows pequeño, ilegible',
    'Skalierung, Zoom, DPI, Windows-Text zu klein, unlesbar',
    'ridimensionamento, zoom, DPI, testo di Windows piccolo, illeggibile',
    'escala, zoom, DPI, texto do Windows pequeno, ilegível',
    'масштаб, масштабирование, DPI, текст Windows мелкий',
    '拡大, 縮小, スケーリング, DPI, Windowsの文字',
    '缩放, 放大, DPI, Windows文字, Windows字体'
  ],
  after_game_close: [
    'fin du jeu, quitter un jeu, après avoir joué, fermeture, revenir',
    'end of game, quit a game, after playing, exit, return',
    'fin del juego, salir de un juego, después de jugar, cerrar, volver',
    'Spielende, Spiel beenden, nach dem Spielen, zurückkehren',
    'fine del gioco, uscire da un gioco, dopo aver giocato, chiusura, tornare',
    'fim do jogo, sair de um jogo, depois de jogar, fechar, voltar',
    'конец игры, выйти из игры, после игры, закрыть, вернуться',
    'ゲーム終了, 終了後, 終わった, ゲームを閉じ',
    '游戏结束, 退出游戏, 关闭游戏, 游戏关闭, 返回'
  ],
  desktop_launch: [
    'lancer un jeu, me demande à chaque fois, question au lancement, ouvrir sur la télé',
    'launch a game, asks every time, question at launch, open on the TV',
    'iniciar un juego, me pregunta cada vez, abrir en la tele',
    'Spiel starten, fragt jedes Mal, auf dem Fernseher öffnen',
    'avviare un gioco, chiede ogni volta, aprire sulla TV',
    'iniciar um jogo, pergunta toda vez, abrir na TV',
    'запуск игры, спрашивает каждый раз, открыть на телевизоре',
    'ゲームを起動, 毎回聞, 毎回確認',
    '启动游戏, 每次都问, 每次询问, 在电视上打开'
  ],
  display: [
    'mauvais écran, choisir la télé, moniteur, autre écran, HDMI, projecteur, s’affiche au mauvais endroit',
    'wrong screen, wrong display, choose the TV, monitor, other screen, HDMI, projector',
    'pantalla equivocada, elegir la tele, monitor, otra pantalla, HDMI, proyector',
    'falscher Bildschirm, Fernseher auswählen, Monitor, anderer Bildschirm, HDMI, Beamer',
    'schermo sbagliato, scegliere la TV, monitor, altro schermo, HDMI, proiettore',
    'tela errada, escolher a TV, monitor, outra tela, HDMI, projetor',
    'не тот экран, выбрать телевизор, монитор, другой экран, HDMI, проектор',
    '違う画面, 別の画面, 間違った画面, モニター, HDMI, プロジェクター, テレビを選',
    '错误的屏幕, 另一个屏幕, 别的屏幕, 显示器, HDMI, 投影, 选择电视'
  ],
  multi_monitor_mode: [
    'moniteur, éteindre mes écrans, deuxième écran, double écran, écran du PC, noir',
    'monitor, turn off my screens, second screen, dual monitor, PC screen, black',
    'monitor, apagar mis pantallas, segunda pantalla, doble monitor, negro',
    'Monitor, Bildschirme ausschalten, zweiter Bildschirm, PC-Bildschirm, schwarz',
    'monitor, spegnere gli schermi, secondo schermo, doppio monitor, nero',
    'monitor, desligar minhas telas, segunda tela, dois monitores, preta',
    'монитор, выключить экраны, второй экран, два монитора, чёрный',
    'モニター, 画面を消, 2画面, デュアル, セカンド, 真っ暗',
    '显示器, 关闭屏幕, 第二个屏幕, 副屏, 双屏, 黑屏'
  ],
  tv_on_pad: [
    'allumer la télé, la télé s’allume, allumer la manette, connecter la manette, automatiquement, comme une console',
    'turn on the TV, TV turns on, turn on the controller, connect the controller, automatically, like a console',
    'encender la tele, encender el mando, conectar el mando, automáticamente',
    'Fernseher einschalten, Controller einschalten, verbinden, automatisch',
    'accendere la TV, accendere il controller, collegare, automaticamente',
    'ligar a TV, ligar o controle, conectar o controle, automaticamente',
    'включить телевизор, включить геймпад, подключить, автоматически',
    'テレビをつけ, コントローラーをつけ, コントローラーの電源, 自動でテレビ',
    '打开电视, 打开手柄, 开启手柄, 手柄开机, 自动切换'
  ],
  quiet_windows: [
    'touches rémanentes, notifications Windows, popup Windows, silence, Ne pas déranger',
    'sticky keys, Windows notifications, Windows popup, silence, do not disturb',
    'teclas especiales, notificaciones de Windows, silencio, no molestar',
    'Einrastfunktion, Windows-Benachrichtigungen, Ruhe, nicht stören',
    'tasti permanenti, notifiche di Windows, silenzio, non disturbare',
    'teclas de aderência, notificações do Windows, silêncio, não perturbe',
    'залипание клавиш, уведомления Windows, тишина, не беспокоить',
    '固定キー, Windowsの通知, おやすみモード, 応答不可',
    '粘滞键, Windows通知, Windows的通知, 勿扰, 免打扰'
  ],
  tv_margin: [
    'coupée, coupé, rogné, déborde, dépasse, bords, bord, overscan, sort de l’écran, trop grande, bandes noires, cadrage',
    'cut off, cropped, edges, edge, borders, overscan, off screen, overflow, too big, black bars, fit',
    'cortada, cortado, recortada, bordes, borde, overscan, se sale de la pantalla, barras negras, encajar',
    'abgeschnitten, Rand, Ränder, Overscan, ragt hinaus, zu groß, schwarze Balken',
    'tagliata, tagliato, bordi, bordo, overscan, esce dallo schermo, barre nere, ritagliata',
    'cortada, cortado, bordas, borda, overscan, sai da tela, barras pretas',
    'обрезан, обрезано, обрезает, края, край, оверскан, выходит за экран, чёрные полосы',
    '端, 切れ, はみ出, オーバースキャン, 黒帯, 見切れ',
    '边缘, 裁, 切掉, 超出, 过扫描, 黑边, 显示不全'
  ],

  /* Son */
  audio: [
    'mauvais endroit, haut-parleurs, enceintes, casque, barre de son, ampli, HDMI, entends rien, pas de son, muet, écouteurs, périphérique',
    'wrong place, wrong device, speakers, headphones, headset, soundbar, receiver, HDMI, can’t hear, no sound, mute, audio device',
    'altavoces, auriculares, cascos, barra de sonido, HDMI, no oigo, no se oye, sin sonido, mudo, dispositivo',
    'Lautsprecher, Kopfhörer, Headset, Soundbar, Receiver, HDMI, höre nichts, kein Ton, stumm, Audiogerät',
    'altoparlanti, casse, cuffie, soundbar, HDMI, non sento, nessun suono, senza audio, muto, dispositivo',
    'alto-falantes, caixas de som, fone, fones, soundbar, HDMI, não ouço, sem som, mudo, dispositivo',
    'колонки, динамики, наушники, саундбар, HDMI, не слышно, нет звука, немой, устройство',
    'スピーカー, ヘッドホン, ヘッドセット, イヤホン, サウンドバー, HDMI, 聞こえない, 音が出ない, 音がしない, 音が出る場所',
    '扬声器, 音箱, 耳机, 回音壁, HDMI, 听不到, 没有声音, 没声音, 声音从'
  ],
  menu_sounds: [
    'bruit, bruits, bips, clic, couper le son des menus, silence, silencieux',
    'noise, beeps, click, turn off menu sounds, mute, silent',
    'ruido, pitidos, clic, quitar el sonido de los menús, silencio',
    'Geräusche, Piepen, Klick, Menütöne ausschalten, stumm, leise',
    'rumore, rumori, bip, clic, togliere i suoni dei menu, silenzio',
    'barulho, bipes, clique, tirar o som dos menus, silêncio',
    'шум, звуки меню, писк, щелчки, отключить звуки, тишина',
    '効果音を消, メニューの音, 操作音, 音を消, うるさい, 静か',
    '菜单声音, 按键音, 关闭声音, 噪音, 静音, 太吵'
  ],
  sounds_volume: [
    'fort, forts, baisser, monter, bruyant, moins fort, sons des menus',
    'loud, louder, quieter, lower, raise, menu sounds',
    'fuerte, alto, bajar, subir, ruidoso, sonidos del menú',
    'laut, lauter, leiser, Menütöne',
    'forte, abbassare, alzare, rumoroso, suoni dei menu',
    'alto, baixar, abaixar, aumentar, barulhento, sons do menu',
    'громко, громкость, тише, убавить, прибавить, звуки меню',
    '音量, 大きすぎ, 小さく, うるさい, 効果音',
    '音量, 太大声, 调低, 调高, 太响, 音效'
  ],
  ambience: [
    'musique de fond, couper la musique, arrêter la musique, musique de l’accueil, musique du menu',
    'background music, stop the music, turn off the music, home music, menu music',
    'música de fondo, quitar la música, parar la música, música del menú',
    'Hintergrundmusik, Musik ausschalten, Musik stoppen, Menümusik',
    'musica di sottofondo, togliere la musica, fermare la musica, musica del menu',
    'música de fundo, tirar a música, parar a música, música do menu',
    'фоновая музыка, выключить музыку, музыка меню',
    'BGM, 音楽を止, 音楽を消, 背景音楽, メニューの音楽',
    '背景音乐, 关闭音乐, 关掉音乐, 菜单音乐'
  ],
  ambience_volume: [
    'musique trop forte, baisser la musique',
    'music too loud, lower the music',
    'música muy alta, bajar la música',
    'Musik zu laut, Musik leiser',
    'musica troppo forte, abbassare la musica',
    'música muito alta, abaixar a música',
    'музыка слишком громкая, сделать музыку тише',
    '音楽の音量, 音楽がうるさい, 音楽が大き',
    '音乐音量, 音乐太大, 音乐太响'
  ],
  sounds: [
    'changer les sons, pack de sons, bruitages, ambiance sonore, thème sonore',
    'change the sounds, sound pack, sound theme',
    'cambiar los sonidos, paquete de sonidos, tema sonoro',
    'Töne ändern, Soundpaket, Klangthema',
    'cambiare i suoni, pacchetto di suoni, tema sonoro',
    'mudar os sons, pacote de sons, tema sonoro',
    'сменить звуки, набор звуков, звуковая схема',
    '音を変え, サウンドパック, 音の種類',
    '更换音效, 音效包, 声音风格'
  ],
  game_audio: [
    'bande-annonce, son de la vidéo, musique du jeu, jaquette, entendre',
    'trailer, video sound, game music, cover, hear',
    'tráiler, sonido del vídeo, música del juego, carátula',
    'Trailer, Videoton, Spielmusik, Cover',
    'trailer, audio del video, musica del gioco, copertina',
    'trailer, som do vídeo, música do jogo, capa',
    'трейлер, звук видео, музыка игры, обложка',
    '予告編, トレーラー, 動画の音, ゲームの音楽',
    '预告片, 视频声音, 游戏音乐'
  ],

  /* Manette */
  menu_vibrations: [
    'vibre, vibrer, vibration, secousse, trembler, retour haptique',
    'vibrate, vibrating, vibration, rumble, shake, haptic',
    'vibra, vibrar, vibración, temblor, háptica',
    'vibriert, Vibration, Rumpeln, haptisch',
    'vibra, vibrare, vibrazione, tremolio, aptico',
    'vibra, vibrar, vibração, tremor, háptico',
    'вибрирует, вибрация, дрожит, тактильная отдача',
    '振動, 震え, バイブ, ブルブル',
    '震动, 振动, 抖动'
  ],
  guide_wake_enabled: [
    'bouton Xbox, bouton PS, bouton Guide, bouton Home, ouvrir avec la manette, raccourci manette',
    'Xbox button, PS button, Guide button, Home button, open with the controller, controller shortcut',
    'botón Xbox, botón PS, botón Guía, botón Home, abrir con el mando, atajo del mando',
    'Xbox-Taste, PS-Taste, Guide-Taste, Home-Taste, mit dem Controller öffnen',
    'pulsante Xbox, pulsante PS, pulsante Guida, pulsante Home, aprire con il controller',
    'botão Xbox, botão PS, botão Guia, botão Home, abrir com o controle',
    'кнопка Xbox, кнопка PS, кнопка Guide, кнопка Home, открыть с геймпада',
    'Xboxボタン, PSボタン, ガイドボタン, ホームボタン, コントローラーで開',
    'Xbox键, PS键, 西瓜键, Home键, 用手柄打开, 用手柄启动'
  ],
  guide_hold_switcher: [
    'passer d’un jeu à l’autre, sélecteur, changer de jeu',
    'switch between games, switcher, task switcher',
    'pasar de un juego a otro, selector, cambiar de juego',
    'zwischen Spielen wechseln, Umschalter',
    'passare da un gioco all’altro, selettore',
    'alternar entre jogos, seletor, trocar de jogo',
    'переключаться между играми, переключатель',
    'ゲームを切り替え, 切り替え',
    '切换游戏, 切换器'
  ],
  dualsense_effects: [
    'lumière de la manette, LED, PS5, couleur de la manette, éteindre la lumière',
    'controller light, LED, PS5, controller color, turn off the light',
    'luz del mando, LED, PS5, color del mando',
    'Controller-Licht, Leuchte, LED, PS5, Farbe des Controllers',
    'luce del controller, LED, PS5, colore del controller',
    'luz do controle, LED, PS5, cor do controle',
    'подсветка геймпада, свет, LED, PS5, цвет геймпада',
    'コントローラーのライト, コントローラーの光, ライトバー, LED, PS5',
    '手柄灯, 手柄的灯, 灯条, LED, PS5'
  ],
  buttons: [
    'icônes, symboles, croix, rond, triangle, A B X Y, PlayStation, Xbox, Switch, Nintendo, mauvais boutons',
    'icons, symbols, glyphs, cross, circle, triangle, A B X Y, PlayStation, Xbox, Switch, Nintendo, wrong buttons',
    'iconos, símbolos, cruz, círculo, triángulo, PlayStation, Xbox, Switch, Nintendo, botones equivocados',
    'Symbole, Tastensymbole, Kreuz, Kreis, Dreieck, PlayStation, Xbox, Switch, Nintendo, falsche Tasten',
    'icone, simboli, croce, cerchio, triangolo, PlayStation, Xbox, Switch, Nintendo, pulsanti sbagliati',
    'ícones, símbolos, xis, círculo, triângulo, PlayStation, Xbox, Switch, Nintendo, botões errados',
    'значки, символы, крестик, круг, треугольник, PlayStation, Xbox, Switch, Nintendo, не те кнопки',
    'ボタン表示, ボタンのアイコン, ボタンの絵, 記号, PlayStation, Xbox, Switch, 任天堂',
    '按键图标, 按钮图标, 按键显示, 图标, PlayStation, Xbox, Switch, 任天堂'
  ],
  pad_test: [
    'dérive, drift, stick bouge tout seul, joystick, manette cassée, bouton ne marche pas, gâchette',
    'drift, stick moves by itself, joystick, broken controller, button not working, trigger',
    'drift, el stick se mueve solo, joystick, mando roto, botón no funciona, gatillo',
    'Drift, Stick bewegt sich von selbst, Joystick, Controller kaputt, Taste funktioniert nicht, Trigger',
    'drift, la levetta si muove da sola, joystick, controller rotto, pulsante non funziona, grilletto',
    'drift, analógico mexe sozinho, joystick, controle quebrado, botão não funciona, gatilho',
    'дрифт, стик двигается сам, джойстик, геймпад сломан, кнопка не работает, курок',
    'ドリフト, スティックが勝手, 勝手に動, ボタンが効かない, ボタンが反応, コントローラーの故障, 壊れ',
    '漂移, 摇杆自己动, 摇杆, 手柄坏, 按键失灵, 按键没反应, 扳机'
  ],
  hotkeys: [
    'touches, combinaison, Ctrl, Alt, clavier',
    'keys, shortcut, combination, Ctrl, Alt, keyboard',
    'teclas, atajo, combinación, Ctrl, Alt, teclado',
    'Tasten, Tastenkürzel, Kombination, Strg, Alt, Tastatur',
    'tasti, scorciatoia, combinazione, Ctrl, Alt, tastiera',
    'teclas, atalho, combinação, Ctrl, Alt, teclado',
    'клавиши, сочетание, Ctrl, Alt, клавиатура',
    'ショートカット, キーボード, Ctrl, Alt',
    '快捷键, 组合键, 键盘, Ctrl, Alt'
  ],
  pad_conflicts: [
    'manette ne marche plus, pas détectée, ne répond pas, double appui, deux fois, Steam Input, DS4Windows, conflit, bug manette',
    'controller not working, not detected, not responding, double input, twice, Steam Input, DS4Windows, conflict',
    'el mando no funciona, no responde, doble pulsación, dos veces, Steam Input, DS4Windows, conflicto',
    'Controller funktioniert nicht, reagiert nicht, doppelte Eingabe, zweimal, Steam Input, DS4Windows, Konflikt',
    'il controller non funziona, non risponde, doppio comando, due volte, Steam Input, DS4Windows, conflitto',
    'controle não funciona, não responde, comando duplicado, duas vezes, Steam Input, DS4Windows, conflito',
    'геймпад не работает, не отвечает, двойное нажатие, дважды, Steam Input, DS4Windows, конфликт',
    'コントローラーが動かない, コントローラーが効かない, コントローラーが反応, 二重, 2回, Steam Input, DS4Windows, 競合',
    '手柄没反应, 手柄不能用, 手柄失灵, 重复输入, 两次, Steam Input, DS4Windows, 冲突'
  ],

  /* Jeux */
  lib_add: [
    'jeu manquant, jeu absent, ne trouve pas mon jeu, exe, dossier, importer un jeu, hors Steam',
    'missing game, can’t find my game, exe, folder, import a game, non-Steam',
    'juego que falta, no encuentra mi juego, exe, carpeta, importar un juego, añadir',
    'fehlendes Spiel, Spiel fehlt, findet mein Spiel nicht, exe, Ordner, Spiel importieren',
    'gioco mancante, manca un gioco, non trova il mio gioco, exe, cartella, importare un gioco',
    'jogo faltando, falta um jogo, não acha meu jogo, exe, pasta, importar um jogo',
    'нет игры, пропала игра, не находит игру, exe, папка, импортировать игру',
    'ゲームがない, ゲームが見つからない, ゲームが出ない, ゲームを追加, exe, フォルダー',
    '缺少游戏, 找不到游戏, 游戏不见, 添加游戏, exe, 文件夹'
  ],
  'page-storage': [
    'disque plein, espace, place, désinstaller, supprimer un jeu, Go, gigas, SSD',
    'disk full, space, free up, uninstall, delete a game, GB, SSD',
    'disco lleno, espacio, liberar, desinstalar, borrar un juego, GB, SSD',
    'Festplatte voll, Speicherplatz, Platz, deinstallieren, Spiel löschen, GB, SSD',
    'disco pieno, spazio, liberare, disinstallare, eliminare un gioco, GB, SSD',
    'disco cheio, espaço, liberar, desinstalar, apagar um jogo, GB, SSD',
    'диск заполнен, место, освободить, удалить игру, ГБ, SSD',
    '容量, 空き, ディスク, アンインストール, ゲームを削除, SSD',
    '磁盘, 空间, 硬盘, 卸载, 删除游戏, SSD'
  ],
  'page-clips': [
    'enregistrer, filmer, vidéo, mes vidéos, replay, capture, capturer, screenshot',
    'record, recording, video, replay, capture, screenshot',
    'grabar, vídeo, repetición, captura, pantallazo',
    'aufnehmen, Aufnahme, Video, Replay, Screenshot',
    'registrare, video, replay, cattura, screenshot',
    'gravar, vídeo, replay, captura, print',
    'записать, запись, видео, повтор, скриншот',
    '録画, 動画, リプレイ, スクリーンショット, スクショ',
    '录制, 录像, 录屏, 视频, 回放, 截图'
  ],
  clips: [
    'enregistrer, filmer, replay, activer les clips, dernières secondes',
    'record, replay, turn on clips, last seconds, instant replay',
    'grabar, repetición, activar los clips, últimos segundos',
    'aufnehmen, Replay, Clips einschalten, letzte Sekunden',
    'registrare, replay, attivare le clip, ultimi secondi',
    'gravar, replay, ativar os clipes, últimos segundos',
    'записывать, повтор, включить клипы, последние секунды',
    '録画, リプレイ, クリップを有効, 直前',
    '录制, 录像, 回放, 开启剪辑, 精彩瞬间'
  ],
  clips_seconds: [
    'plus long, plus court, secondes, minutes, durée de la vidéo',
    'longer, shorter, seconds, minutes, length',
    'más largo, más corto, segundos, minutos, duración',
    'länger, kürzer, Sekunden, Minuten, Länge',
    'più lungo, più corto, secondi, minuti, durata',
    'mais longo, mais curto, segundos, minutos, duração',
    'длиннее, короче, секунды, минуты, длительность',
    '長く, 短く, 秒, 分, 長さ',
    '更长, 更短, 秒, 分钟, 时长'
  ],
  clips_height: [
    'qualité des clips, qualité vidéo, clip flou',
    'clip quality, video quality, blurry clip',
    'calidad de los clips, calidad de vídeo, clip borroso',
    'Clip-Qualität, Videoqualität, Clip unscharf',
    'qualità delle clip, qualità video, clip sfocata',
    'qualidade dos clipes, qualidade do vídeo, clipe borrado',
    'качество клипов, качество видео, клип размытый',
    'クリップの画質, 録画の画質, 動画の画質',
    '剪辑画质, 录像画质, 视频画质'
  ],
  clips_folder: [
    'où sont mes vidéos, emplacement, enregistrer ailleurs, autre disque',
    'where are my videos, location, save elsewhere, other drive',
    'dónde están mis vídeos, ubicación, guardar en otro sitio, otro disco',
    'wo sind meine Videos, Speicherort, woanders speichern, anderes Laufwerk',
    'dove sono i miei video, posizione, salvare altrove, altro disco',
    'onde estão meus vídeos, local, salvar em outro lugar, outro disco',
    'где мои видео, расположение, сохранять в другое место, другой диск',
    '保存先, 保存場所, 動画はどこ',
    '保存位置, 视频在哪, 存储位置, 其他硬盘'
  ],
  gesture_clip: [
    'bouton pour enregistrer, raccourci clip',
    'button to record, clip shortcut',
    'botón para grabar, atajo de clip',
    'Taste zum Aufnehmen, Clip-Tastenkürzel',
    'pulsante per registrare, scorciatoia clip',
    'botão para gravar, atalho de clipe',
    'кнопка записи, сочетание для клипа',
    '録画ボタン, 録画するボタン, クリップのボタン',
    '录制按键, 录像按键, 剪辑按键'
  ],
  gesture_image: [
    'screenshot, photo, bouton capture, image du jeu',
    'screenshot, photo, picture, capture button',
    'pantallazo, foto, captura de pantalla, botón de captura',
    'Screenshot, Bildschirmfoto, Foto, Aufnahmetaste',
    'screenshot, foto, schermata, pulsante di cattura',
    'print, foto, captura de tela, botão de captura',
    'скриншот, снимок экрана, фото, кнопка снимка',
    'スクリーンショット, スクショ, 写真, 撮影',
    '截图, 截屏, 照片, 拍照'
  ],
  'page-collections': [
    'ranger mes jeux, catégories, groupe, liste, dossier de jeux',
    'organize my games, categories, group, list, folder of games',
    'ordenar mis juegos, categorías, grupo, lista',
    'Spiele ordnen, Kategorien, Gruppe, Liste, Sammlung',
    'ordinare i miei giochi, categorie, gruppo, lista, raccolta',
    'organizar meus jogos, categorias, grupo, lista, coleção',
    'упорядочить игры, категории, группа, список, подборка',
    'ゲームを整理, カテゴリ, グループ, リスト',
    '整理游戏, 分类, 分组, 列表, 收藏夹'
  ],
  'page-online': [
    'abonnement, cloud, streaming de jeux, jeu en ligne',
    'subscription, cloud, cloud gaming',
    'suscripción, nube, juego en la nube',
    'Abo, Cloud, Cloud-Gaming',
    'abbonamento, cloud, gioco in cloud',
    'assinatura, nuvem, jogo na nuvem',
    'подписка, облако, облачный гейминг',
    'サブスク, クラウド',
    '订阅, 云游戏, 云端'
  ],
  deals: [
    'promo, promotions, soldes, réductions, acheter, pas cher',
    'sale, discount, discounts, buy, cheap',
    'rebajas, descuento, descuentos, comprar, barato',
    'Rabatt, Rabatte, reduziert, kaufen, günstig',
    'sconti, sconto, saldi, comprare, economico',
    'promoção, desconto, descontos, comprar, barato',
    'распродажа, скидка, купить, дёшево',
    'セール, 割引, 値引き, 購入, 安い',
    '打折, 折扣, 促销, 购买, 便宜'
  ],
  free_games: [
    'gratuit, gratuits, cadeau, cadeaux, promotion',
    'free, gift, giveaway',
    'gratis, regalo, regalados',
    'gratis, kostenlos, Geschenk, verschenkt',
    'gratis, gratuiti, regalo, omaggio',
    'grátis, de graça, presente, brinde',
    'бесплатно, бесплатные, подарок, раздача',
    '無料, タダ, プレゼント, 配布',
    '免费, 赠送, 白嫖, 喜加一'
  ],
  game_pass: [
    'Xbox, Microsoft, abonnement',
    'Xbox, Microsoft, subscription',
    'Xbox, Microsoft, suscripción',
    'Xbox, Microsoft, Abo',
    'Xbox, Microsoft, abbonamento',
    'Xbox, Microsoft, assinatura',
    'Xbox, Microsoft, подписка',
    'Xbox, マイクロソフト, ゲームパス, サブスク',
    'Xbox, 微软, 订阅'
  ],
  xcloud: [
    'xCloud, sans installer, jeu en ligne, cloud',
    'xCloud, without installing, cloud',
    'xCloud, sin instalar, nube',
    'xCloud, ohne Installation, Cloud',
    'xCloud, senza installare, cloud',
    'xCloud, sem instalar, nuvem',
    'xCloud, без установки, облако',
    'xCloud, インストールなし, クラウド',
    'xCloud, 无需安装, 云游戏'
  ],
  luna: [
    'Prime Gaming, cloud, sans installer',
    'Prime Gaming, cloud, without installing',
    'Prime Gaming, nube, sin instalar',
    'Prime Gaming, Cloud, ohne Installation',
    'Prime Gaming, cloud, senza installare',
    'Prime Gaming, nuvem, sem instalar',
    'Prime Gaming, облако, без установки',
    'Prime Gaming, クラウド, アマゾン',
    'Prime Gaming, 云游戏, 亚马逊'
  ],
  gfn: [
    'GFN, Nvidia, cloud, sans installer',
    'GFN, Nvidia, cloud, without installing',
    'GFN, Nvidia, nube, sin instalar',
    'GFN, Nvidia, Cloud, ohne Installation',
    'GFN, Nvidia, cloud, senza installare',
    'GFN, Nvidia, nuvem, sem instalar',
    'GFN, Nvidia, облако, без установки',
    'GFN, Nvidia, クラウド, インストールなし',
    'GFN, 英伟达, 云游戏, 无需安装'
  ],
  lib_rescan: [
    'rafraîchir, rescanner, jaquette manquante, image manquante, nouveau jeu n’apparaît pas, bibliothèque',
    'refresh, rescan, missing cover, missing artwork, new game not showing, library',
    'actualizar, volver a buscar, falta la carátula, juego nuevo no aparece, biblioteca',
    'aktualisieren, neu suchen, Cover fehlt, neues Spiel erscheint nicht, Bibliothek',
    'aggiornare, nuova scansione, copertina mancante, nuovo gioco non appare, libreria',
    'atualizar, procurar de novo, capa faltando, jogo novo não aparece, biblioteca',
    'обновить, пересканировать, нет обложки, новая игра не появилась, библиотека',
    '再スキャン, カバーがない, 画像がない, 新しいゲームが出ない, ライブラリ',
    '重新扫描, 刷新, 缺少封面, 没有封面, 新游戏不显示, 游戏库'
  ],
  'page-emulation': [
    'émulateur, roms, rétro, vieux jeux, PS2, GameCube, Nintendo, Dolphin, RetroArch',
    'emulator, roms, retro, old games, PS2, GameCube, Nintendo, Dolphin, RetroArch',
    'emulador, roms, retro, juegos antiguos, PS2, GameCube, Nintendo, Dolphin, RetroArch',
    'Emulator, ROMs, Retro, alte Spiele, PS2, GameCube, Nintendo, Dolphin, RetroArch',
    'emulatore, rom, retro, vecchi giochi, PS2, GameCube, Nintendo, Dolphin, RetroArch',
    'emulador, roms, retrô, jogos antigos, PS2, GameCube, Nintendo, Dolphin, RetroArch',
    'эмулятор, ромы, ретро, старые игры, PS2, GameCube, Nintendo, Dolphin, RetroArch',
    'エミュレーター, エミュ, レトロ, 昔のゲーム, ROM, PS2, Dolphin, RetroArch',
    '模拟器, 复古, 老游戏, 怀旧, ROM, PS2, Dolphin, RetroArch'
  ],
  lib_hidden: [
    'cacher un jeu, jeu disparu, réafficher, retrouver un jeu, afficher un jeu caché',
    'hide a game, disappeared, show again, unhide, hidden',
    'esconder un juego, juego desaparecido, volver a mostrar, oculto',
    'Spiel verstecken, verschwunden, wieder anzeigen, ausgeblendet',
    'nascondere un gioco, gioco sparito, mostrare di nuovo, nascosto',
    'esconder um jogo, jogo sumiu, mostrar de novo, oculto',
    'скрыть игру, игра исчезла, показать снова, скрытые',
    'ゲームを隠, ゲームが消え, 非表示, 再表示',
    '隐藏游戏, 游戏消失, 重新显示, 取消隐藏'
  ],
  moments_enabled: [
    'dernière partie, reprendre, image de la partie, souvenir',
    'last session, resume, picture of the game, remember',
    'última partida, retomar, imagen de la partida, recordar',
    'letzte Sitzung, fortsetzen, Bild vom Spiel, erinnern',
    'ultima partita, riprendere, immagine della partita, ricordare',
    'última partida, retomar, imagem da partida, lembrar',
    'последняя сессия, продолжить, снимок игры, помнить',
    '前回, 続きから, 最後の画面',
    '上次, 继续游戏, 最后画面'
  ],
  'page-stream': [
    'téléphone, tablette, Moonlight, Sunshine, à distance, autre pièce, portable',
    'phone, tablet, Moonlight, Sunshine, remote, other room, laptop, streaming',
    'teléfono, móvil, tableta, Moonlight, Sunshine, a distancia, otra habitación, portátil',
    'Handy, Smartphone, Tablet, Moonlight, Sunshine, aus der Ferne, anderes Zimmer, Laptop, streamen',
    'telefono, cellulare, tablet, Moonlight, Sunshine, a distanza, altra stanza, portatile',
    'telefone, celular, tablet, Moonlight, Sunshine, à distância, outro cômodo, notebook',
    'телефон, планшет, Moonlight, Sunshine, удалённо, другая комната, ноутбук',
    'スマホ, 携帯電話, タブレット, Moonlight, Sunshine, リモート, 別の部屋, ノートパソコン',
    '手机, 平板, Moonlight, Sunshine, 远程, 串流, 另一个房间, 笔记本'
  ],

  /* Apparence */
  theme: [
    'mode sombre, clair, couleur de fond, noir, OLED, apparence, habillage',
    'dark mode, light, background color, black, OLED, skin, look',
    'modo oscuro, claro, color de fondo, negro, OLED, aspecto',
    'Dunkelmodus, dunkel, hell, Hintergrundfarbe, schwarz, OLED, Aussehen',
    'modalità scura, scuro, chiaro, colore di sfondo, nero, OLED, aspetto',
    'modo escuro, claro, cor de fundo, preto, OLED, aparência',
    'тёмная тема, светлая, цвет фона, чёрный, OLED, внешний вид',
    'ダークモード, 背景色, 黒, 暗い, OLED, 見た目',
    '深色, 暗色, 浅色, 背景颜色, 黑色, OLED, 外观'
  ],
  theme_shop: [
    'télécharger un thème, nouveaux thèmes, installer un thème, personnaliser',
    'download a theme, new themes, install a theme, customize',
    'descargar un tema, temas nuevos, instalar un tema, personalizar',
    'Design herunterladen, neue Designs, installieren, anpassen',
    'scaricare un tema, nuovi temi, installare un tema, personalizzare',
    'baixar um tema, novos temas, instalar um tema, personalizar',
    'скачать тему, новые темы, установить тему, настроить под себя',
    'テーマをダウンロード, 新しいテーマ, カスタマイズ',
    '下载主题, 新主题, 安装主题, 个性化'
  ],
  home_look: [
    'disposition, présentation, grille, liste, comme une PS5, comme une Switch, interface, page d’accueil',
    'layout, presentation, grid, list, like a PS5, like a Switch, interface, home screen',
    'disposición, presentación, cuadrícula, como una PS5, como una Switch, interfaz, pantalla de inicio',
    'Anordnung, Darstellung, Raster, wie eine PS5, wie eine Switch, Oberfläche, Startbildschirm',
    'disposizione, presentazione, griglia, come una PS5, come una Switch, interfaccia, schermata iniziale',
    'disposição, apresentação, grade, como um PS5, como um Switch, interface, tela inicial',
    'расположение, вид, сетка, как PS5, как Switch, интерфейс, главный экран',
    'レイアウト, グリッド, PS5のよう, PS5みたい, Switchのよう, ホーム画面',
    '布局, 网格, 像PS5, 像Switch, 界面, 主屏幕'
  ],
  theme_evening: [
    'nuit, soir, sombre le soir, automatique',
    'night, evening, dark at night, automatic',
    'noche, oscuro por la noche, automático',
    'Nacht, Abend, abends dunkel, automatisch',
    'notte, sera, scuro di sera, automatico',
    'noite, escuro à noite, automático',
    'ночь, вечер, темнее вечером, автоматически',
    '夜, 夕方, 夜は暗',
    '夜间, 晚上, 夜晚, 自动变暗'
  ],
  dusk: [
    'yeux, mal aux yeux, fatigue, éblouit, trop lumineux, trop clair, nuit, luminosité, écran jaune, orange',
    'eyes, eye strain, tired, glare, too bright, night light, brightness, yellow screen, orange',
    'ojos, vista cansada, deslumbra, brillante, luz nocturna, brillo, pantalla amarilla, naranja',
    'Augen, Augen tun weh, müde, blendet, zu hell, Nachtlicht, Helligkeit, Bildschirm gelb, orange',
    'occhi, affatica gli occhi, stanchi, abbaglia, luminoso, luce notturna, luminosità, schermo giallo, arancione',
    'olhos, vista cansada, ofusca, claro demais, brilhante, luz noturna, brilho, tela amarela, laranja',
    'глаза, болят глаза, устают, слепит, слишком ярко, ночной свет, яркость, жёлтый экран, оранжевый',
    '目が疲れ, 目が痛, まぶし, 眩し, 明るすぎ, 明るさ, ナイトモード, 黄色',
    '眼睛, 护眼, 刺眼, 太亮, 亮度, 夜灯, 屏幕发黄, 偏黄'
  ],
  accent: [
    'changer la couleur, bleu, rouge, vert, rose, violet, jaune',
    'change the color, blue, red, green, pink, purple, yellow, accent',
    'cambiar el color, azul, rojo, verde, rosa, morado, amarillo',
    'Farbe ändern, blau, rot, grün, rosa, lila, gelb, Akzent',
    'cambiare il colore, blu, rosso, verde, rosa, viola, giallo',
    'mudar a cor, azul, vermelho, verde, rosa, roxo, amarelo',
    'изменить цвет, синий, красный, зелёный, розовый, фиолетовый, жёлтый',
    '色を変え, 青, 赤, 緑, ピンク, 紫, 黄色',
    '更改颜色, 换颜色, 蓝色, 红色, 绿色, 粉色, 紫色, 黄色'
  ],
  ambilight: [
    'la couleur change toute seule, couleur automatique, suivre le jeu',
    'color changes by itself, automatic color, follow the game',
    'el color cambia solo, color automático, seguir el juego',
    'Farbe ändert sich von selbst, automatische Farbe',
    'il colore cambia da solo, colore automatico',
    'a cor muda sozinha, cor automática',
    'цвет меняется сам, автоматический цвет',
    '色が勝手に変わ, 自動で色',
    '颜色自己变, 自动变色'
  ],
  frame: [
    'sélection, contour, je ne vois pas ce qui est choisi, brillant, surbrillance',
    'selection, outline, can’t see what is selected, glow, highlight',
    'selección, contorno, no veo lo que está elegido, brillo, resaltado',
    'Auswahl, Umrandung, sehe nicht was ausgewählt ist, Leuchten, Hervorhebung',
    'selezione, contorno, non vedo cosa è selezionato, bagliore, evidenziazione',
    'seleção, contorno, não vejo o que está selecionado, brilho, destaque',
    'выделение, контур, не видно что выбрано, свечение, подсветка',
    '選択枠, 選択中, 枠, 光る, ハイライト',
    '选中框, 选择框, 边框, 发光, 高亮'
  ],
  backdrop: [
    'fond d’écran, arrière-plan, ma photo, image de fond',
    'wallpaper, background, my photo, my picture',
    'fondo de pantalla, mi foto, imagen de fondo',
    'Hintergrundbild, Hintergrund, mein Foto',
    'sfondo, la mia foto, immagine di sfondo',
    'papel de parede, plano de fundo, minha foto',
    'обои, фон, моё фото, фоновое изображение',
    '壁紙, 背景, 自分の写真',
    '壁纸, 背景, 我的照片, 背景图片'
  ],
  shape: [
    'carré, vertical, format, taille des jaquettes, pochettes',
    'square, vertical, format, cover size, box art',
    'cuadrado, vertical, formato, tamaño de las carátulas',
    'quadratisch, hochkant, Format, Covergröße',
    'quadrato, verticale, formato, dimensione delle copertine',
    'quadrado, vertical, formato, tamanho das capas',
    'квадратные, вертикальные, формат, размер обложек',
    '正方形, 縦長, カバーの形, カバーの大きさ',
    '方形, 竖版, 封面形状, 封面大小'
  ],
  home_info: [
    'description, détails, trop de texte, épurer, note, durée',
    'description, details, too much text, clean, rating, length',
    'descripción, detalles, demasiado texto, limpio, nota, duración',
    'Beschreibung, Details, zu viel Text, aufgeräumt, Bewertung, Dauer',
    'descrizione, dettagli, troppo testo, pulito, voto, durata',
    'descrição, detalhes, texto demais, limpo, nota, duração',
    'описание, подробности, слишком много текста, убрать лишнее, оценка',
    '説明, 詳細, 文字が多, すっきり, 評価',
    '描述, 详情, 文字太多, 简洁, 评分'
  ],
  poster_badges: [
    'pourcentage, progression, terminé, barre',
    'percentage, progress, completed, bar',
    'porcentaje, progreso, terminado, barra',
    'Prozent, Fortschritt, abgeschlossen, Balken',
    'percentuale, progressi, completato, barra',
    'porcentagem, progresso, concluído, barra',
    'процент, прогресс, пройдено, полоса',
    'パーセント, 進行度, 進捗, クリア済み',
    '百分比, 进度, 已完成, 通关'
  ],
  video_preview: [
    'bande-annonce, trailer, vidéo se lance toute seule, lecture automatique',
    'trailer, video plays by itself, autoplay',
    'tráiler, el vídeo empieza solo, reproducción automática',
    'Trailer, Video startet von selbst, automatische Wiedergabe',
    'trailer, il video parte da solo, riproduzione automatica',
    'trailer, o vídeo começa sozinho, reprodução automática',
    'трейлер, видео запускается само, автовоспроизведение',
    '予告編, トレーラー, 動画が勝手, 自動再生',
    '预告片, 视频自动播放, 自动播放'
  ],
  brand: [
    'ours, enlever le logo, Vesper en haut à gauche',
    'bear, remove the logo, top left',
    'oso, quitar el logo, arriba a la izquierda',
    'Bär, Logo entfernen, oben links',
    'orso, togliere il logo, in alto a sinistra',
    'urso, tirar o logo, canto superior esquerdo',
    'медведь, убрать логотип, слева вверху',
    'クマ, 熊, ロゴを消, 左上',
    '熊, 去掉标志, 隐藏标志, 左上角'
  ],
  'page-layout': [
    'déplacer, réorganiser, ordre, trier, masquer une rangée, favoris',
    'move, rearrange, order, sort, hide a row, favorites',
    'mover, reorganizar, orden, ordenar, ocultar una fila, favoritos',
    'verschieben, neu anordnen, Reihenfolge, sortieren, Reihe ausblenden, Favoriten',
    'spostare, riordinare, ordine, nascondere una riga, preferiti',
    'mover, reorganizar, ordem, ordenar, ocultar uma fileira, favoritos',
    'переместить, порядок, сортировать, скрыть ряд, избранное',
    '並べ替え, 並び順, 移動, 順番, 列を隠, お気に入り',
    '移动, 重新排列, 顺序, 排序, 隐藏一行, 收藏'
  ],
  favorites_sort: [
    'trier les favoris, classer',
    'sort favorites',
    'ordenar los favoritos',
    'Favoriten sortieren',
    'ordinare i preferiti',
    'ordenar os favoritos',
    'сортировать избранное',
    'お気に入りの順, お気に入りを並べ',
    '收藏排序, 收藏的顺序'
  ],
  boot: [
    'intro, introduction, logo au lancement, démarrage trop long, étoiles, planètes',
    'intro, splash, logo at launch, startup too long, stars, planets',
    'intro, introducción, logo al iniciar, inicio muy largo, estrellas, planetas',
    'Intro, Logo beim Start, Start zu lang, Sterne, Planeten',
    'intro, logo all’avvio, avvio troppo lungo, stelle, pianeti',
    'intro, abertura, logo ao iniciar, início demorado, estrelas, planetas',
    'заставка при запуске, интро, логотип, долгий запуск, звёзды, планеты',
    'イントロ, 起動画面, 起動アニメ, 星, 惑星',
    '开场, 启动动画, 启动画面, 星星, 行星'
  ],
  saver: [
    'économiseur d’écran, marquage OLED, burn-in, inactif, écran noir, écran s’assombrit',
    'screensaver, OLED burn-in, idle, black screen, screen dims',
    'salvapantallas, quemado OLED, inactivo, pantalla negra, se oscurece',
    'Bildschirmschoner, OLED-Einbrennen, inaktiv, schwarzer Bildschirm, wird dunkel',
    'salvaschermo, burn-in OLED, inattivo, schermo nero, si oscura',
    'protetor de tela, burn-in OLED, inativo, tela preta, escurece',
    'заставка, выгорание OLED, бездействие, чёрный экран, темнеет',
    'スクリーンセーバー, 焼き付き, OLED, 放置, 画面が暗く',
    '屏保, 屏幕保护, 烧屏, OLED, 闲置, 屏幕变暗'
  ],

  /* Accessibilité */
  density: [
    'texte trop petit, écrit, petit, petite, gros, grand, agrandir, police, lettres, illisible, lire, lisible, loin, zoom',
    'text too small, small text, small, tiny, big, bigger, larger, font, letters, unreadable, read, readable, far, zoom',
    'texto demasiado pequeño, texto pequeño, pequeño, pequeña, grande, agrandar, fuente, letra, letras, ilegible, leer, lejos, zoom',
    'Text zu klein, klein, groß, größer, vergrößern, Schrift, Schriftgröße, Buchstaben, unlesbar, lesen, weit weg, Zoom',
    'testo troppo piccolo, piccolo, piccola, grande, ingrandire, carattere, scritte, illeggibile, leggere, lontano, zoom',
    'texto pequeno, texto está pequeno, pequeno, pequena, grande, aumentar, fonte, letra, letras, ilegível, ler, longe, zoom',
    'мелкий текст, маленький, большой, крупнее, увеличить, шрифт, буквы, нечитаемо, читать, далеко',
    '文字が小さ, 文字, フォント, 小さい, 小さすぎ, 大きく, 読めない, 読みにく, 遠く',
    '字太小, 文字, 字体, 太小, 放大, 变大, 看不清, 看不见, 远处'
  ],
  contrast: [
    'malvoyant, vue, lisibilité, texte gris, mal voir, transparence',
    'low vision, visibility, grey text, hard to see, transparency',
    'baja visión, visibilidad, texto gris, veo mal, transparencia',
    'Sehschwäche, schlecht sehen, Lesbarkeit, grauer Text, Transparenz',
    'ipovedente, visibilità, testo grigio, vedo male, trasparenza',
    'baixa visão, visibilidade, texto cinza, enxergo mal, transparência',
    'слабое зрение, плохо видно, серый текст, прозрачность',
    '視力, 見にくい, 見えにくい, 灰色の文字, 透明',
    '视力, 看不清楚, 灰色文字, 透明'
  ],
  motion: [
    'mouvement, réduire, mal au cœur, nausée, effets, transitions, bouge trop',
    'motion, movement, reduce, motion sickness, dizzy, effects, transitions',
    'movimiento, reducir, mareo, efectos, transiciones',
    'Bewegung, reduzieren, Übelkeit, schwindlig, Effekte, Übergänge',
    'movimento, ridurre, nausea, effetti, transizioni',
    'movimento, reduzir, enjoo, efeitos, transições',
    'движение, уменьшить, укачивает, эффекты, переходы',
    '動きを減ら, 酔う, 画面酔い, エフェクト, 動きが多',
    '动态效果, 减少动画, 头晕, 眩晕, 特效, 过渡'
  ],
  message_scale: [
    'message disparaît trop vite, pas le temps de lire, plus longtemps, rester affiché',
    'message disappears too fast, no time to read, longer, stay on screen',
    'el mensaje desaparece muy rápido, no da tiempo a leer, más tiempo',
    'Meldung verschwindet zu schnell, keine Zeit zum Lesen, länger anzeigen',
    'il messaggio sparisce troppo in fretta, tempo di leggere, più a lungo',
    'a mensagem some rápido demais, tempo de ler, mais tempo',
    'сообщение исчезает слишком быстро, не успеваю прочитать, дольше',
    'メッセージがすぐ消え, 消えるのが早, 読む時間, 長く表示',
    '消息消失太快, 来不及看, 显示更久, 停留'
  ],
  swap_confirm: [
    'échanger les boutons, A et B, valider, annuler, boutons inversés, Nintendo, japonais',
    'swap buttons, A and B, confirm, cancel, reversed buttons, Nintendo, Japanese',
    'intercambiar botones, A y B, confirmar, cancelar, botones invertidos, Nintendo',
    'Tasten tauschen, A und B, bestätigen, abbrechen, vertauscht, Nintendo',
    'scambiare i pulsanti, A e B, confermare, annullare, pulsanti invertiti, Nintendo',
    'trocar os botões, A e B, confirmar, cancelar, botões invertidos, Nintendo',
    'поменять кнопки, A и B, подтвердить, отмена, перепутаны кнопки, Nintendo',
    'ボタンを入れ替え, ボタンが逆, 決定ボタン, AとB, 任天堂',
    '交换按键, 按键反了, 确认键, 取消键, A和B, 任天堂'
  ],

  /* Notifications */
  notify: [
    'désactiver les notifications, trop de messages, ne plus voir les messages, silence',
    'turn off notifications, too many messages, stop messages, silence',
    'desactivar las notificaciones, demasiados mensajes, silencio',
    'Benachrichtigungen ausschalten, zu viele Meldungen, Ruhe',
    'disattivare le notifiche, troppi messaggi, silenzio',
    'desativar as notificações, mensagens demais, silêncio',
    'отключить уведомления, слишком много сообщений, тишина',
    '通知を消, 通知をオフ, メッセージが多',
    '关闭通知, 消息太多, 不显示消息'
  ],
  overlay_notifications: [
    'pendant que je joue, en jeu, message gênant, succès, batterie',
    'while I play, in game, overlay, achievements, battery',
    'mientras juego, en el juego, superposición, logros, batería',
    'während ich spiele, im Spiel, Overlay, Erfolge, Akku',
    'mentre gioco, nel gioco, sovrapposizione, obiettivi, batteria',
    'enquanto jogo, no jogo, sobreposição, conquistas, bateria',
    'во время игры, в игре, оверлей, достижения, батарея',
    'ゲーム中, プレイ中, オーバーレイ, 実績, バッテリー',
    '游戏中, 玩游戏时, 覆盖, 成就, 电量'
  ],
  discord_status: [
    'statut, amis, vie privée, ce que je joue, activité, présence',
    'status, friends, privacy, what I play, activity, rich presence',
    'estado, amigos, privacidad, a qué juego, actividad',
    'Status, Freunde, Privatsphäre, was ich spiele, Aktivität',
    'stato, amici, privacy, a cosa gioco, attività',
    'status, amigos, privacidade, o que jogo, atividade',
    'статус, друзья, приватность, во что играю, активность',
    'ディスコード, ステータス, 友達, フレンド, プライバシー',
    '状态, 好友, 朋友, 隐私, 我在玩'
  ],

  /* Aide */
  report: [
    'bug, plantage, plante, erreur, aide, contacter, ne marche pas, support, problème',
    'bug, crash, error, help, contact, not working, support, problem',
    'error, fallo, se cierra, ayuda, contactar, no funciona, soporte, problema',
    'Fehler, Absturz, stürzt ab, Hilfe, Kontakt, funktioniert nicht, Support, Problem',
    'bug, errore, si blocca, aiuto, contattare, non funziona, supporto, problema',
    'bug, erro, trava, ajuda, contato, não funciona, suporte, problema',
    'баг, ошибка, вылетает, помощь, связаться, не работает, поддержка, проблема',
    'バグ, 不具合, エラー, 落ちる, 助けて, 問い合わせ, サポート, 問題',
    '错误, 故障, 崩溃, 闪退, 帮助, 联系, 客服, 问题'
  ],
  tour: [
    'tutoriel, apprendre, comment ça marche, découvrir, mode d’emploi',
    'tutorial, learn, how does it work, discover, manual',
    'tutorial, aprender, cómo funciona, descubrir, manual',
    'Tutorial, lernen, wie funktioniert das, Anleitung',
    'tutorial, imparare, come funziona, scoprire, manuale',
    'tutorial, aprender, como funciona, descobrir, manual',
    'обучение, научиться, как это работает, инструкция',
    'チュートリアル, 使い方, 説明書',
    '教程, 学习, 怎么用, 使用方法, 说明书'
  ],
  setup_wizard: [
    'recommencer, réinitialiser, tout reconfigurer, depuis le début, configuration',
    'start over, reset, set up again, from the beginning, configuration',
    'empezar de nuevo, restablecer, volver a configurar, desde el principio',
    'von vorn, zurücksetzen, neu einrichten, Einrichtung',
    'ricominciare, reimpostare, riconfigurare, dall’inizio',
    'recomeçar, redefinir, configurar de novo, do início',
    'начать заново, сбросить, настроить заново, с начала',
    '最初から, リセット, 初期設定, やり直',
    '重新开始, 重置, 重新设置, 初始设置, 从头'
  ],
  logs: [
    'log, logs, fichier journal, diagnostic',
    'log, log file, diagnostics',
    'log, archivo de registro, diagnóstico',
    'Log, Logdatei, Diagnose',
    'log, file di registro, diagnostica',
    'log, arquivo de registro, diagnóstico',
    'лог, логи, файл журнала, диагностика',
    'ログ, 診断',
    '日志, 诊断'
  ],
  'page-about': [
    'numéro de version, vie privée, données personnelles, auteur, licence libre',
    'version number, privacy, personal data, author, open source',
    'número de versión, privacidad, datos personales, autor',
    'Versionsnummer, Datenschutz, persönliche Daten, Autor',
    'numero di versione, privacy, dati personali, autore',
    'número da versão, privacidade, dados pessoais, autor',
    'номер версии, конфиденциальность, личные данные, автор',
    'バージョン番号, プライバシー, 個人情報, 作者',
    '版本号, 隐私, 个人数据, 作者'
  ]
};

/** Les mots d'un réglage dans une langue, un par un */
export function searchWords(id: string | undefined, locale: string): string[] {
  const words = id && WORDS[id];
  return words ? words[LANGS.indexOf(locale)].split(', ') : [];
}

/** Pour les tests : chaque réglage décrit, et ses lignes */
export const searchWordsTable = () => ({ langs: LANGS, words: WORDS });
