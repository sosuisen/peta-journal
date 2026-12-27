# 視覚的フィンガープリント表現(identicon 等)のユーザビリティ・セキュリティ評価に関する論文

調査上の注意(全体に共通)
- 本セッションでは WebFetch が全ホスト(arxiv.org, users.ece.cmu.edu, cups.cs.cmu.edu, www.csie.ntu.edu.tw, www.dirk-loss.de, nsaxena.engr.tamu.edu)で名前解決に失敗し、論文本文を直接読めなかった。以下の内容は検索結果(抄録・書誌ページのスニペット)で確認できた範囲に限る。
- 各文献に「確認状況」を付けた。「確認済」は検索結果で題名・著者・年・会議名が確認できたもの。「一部未確認」は該当項目を明記。
- 本文中の数値(攻撃検知率など)は、検索スニペットに出たものだけを記載。出なかった数値は Gaps に回した。

## 1. グラフィカル表現とテキスト表現を比較したユーザスタディは何か

### Takeaway
直接比較の中核は Hsiao et al. (ACSAC 2009, 400人超)、Tan et al. (CHI 2017, 661人)、Olembo et al. (EISMC 2013 / IMCS 2014) の3系統で、グラフィカル表現は「速く直感的だが方式ごとに精度のばらつきが大きい」という結論が共通する。テキスト側の基準研究は Dechand et al. (USENIX Security 2016, 1,047人) で、文・単語ベースが16進より攻撃検知率・主観評価とも良い。

### Cited Findings

**[P1] Perrig & Song 1999(起点となる提案論文)**
- Adrian Perrig, Dawn Song, "Hash Visualization: a New Technique to improve Real-World Security", 1999(CMU)。意味のない文字列を構造化画像に置き換える「ハッシュ可視化」を提案し、ルート鍵検証とユーザ認証に適用。プロトタイプ Random Art はビット列を乱数シードにして各ピクセルの RGB 値を決める関数を生成する。色覚特性への言及は検索結果上では確認できず。確認状況: 題名・著者・年は確認済。会議名(CrypTEC '99 とされる)は検索では裏付けが取れず未確認 — [CMU 著者ページ](https://users.ece.cmu.edu/~adrian/projects/validation/index.html); [PDF コピー](https://azrael.digipen.edu/~mmead/www/Courses/CS180/HashVisualization.pdf)

**[P2] Hsiao et al. 2009**
- Hsu-Chun Hsiao ほか(PDF は9名著者)、"A Study of User-Friendly Hash Comparison Schemes", ACSAC 2009, Honolulu, pp. 105–114, DOI 10.1109/ACSAC.2009.20。400人超のオンラインユーザスタディで、数字・単語・文・画像によるハッシュ表現の比較精度と所要時間を評価。既存方式に加え Flag Extension と漢字・日本語文字・ハングルの3方式を新規に提案。幅広いユーザで速く正確に比較できる方式は少数だったと報告。確認状況: 題名・筆頭著者・年・会議・DOI は確認済。共著者の全氏名は未確認(リポジトリによって6名表記と9名表記がある) — [著者 PDF](https://www.csie.ntu.edu.tw/~hchsiao/pub/2009_acsac.pdf); [HKBU リポジトリ](https://scholars.hkbu.edu.hk/en/publications/a-study-of-user-friendly-hash-comparison-schemes-2/)
- 後続研究による要約では、精度と応答時間で成績が良かったのは Base32, Random Art, T-Flag, Flag Extension(二次情報)— [Olembo et al. プレプリント](https://huelsing.net/wordpress/wp-content/uploads/2013/05/haisa-visualhash.pdf)

**[P3] Olembo et al. 2013 / 2014(CLPS / SCoP)**
- M. Maina Olembo, Timo Kilian, Simon Stockhardt, Andreas Hülsing, Melanie Volkamer, "Developing and Testing a Visual Hash Scheme", EISMC 2013 (Lisbon, 2013年5月8–10日), pp. 91–100。「既存の視覚ハッシュは人が30ビット超を十分に区別できない」という批判を出発点に、色・模様・形で60ビットを区別可能に符号化する CLPS を反復的なパイロット調査で設計。https 証明書検証と遠隔電子投票の検証を模した追試2件を実施。確認状況: 確認済(著者表記は出典間で若干の揺れあり) — [ATHENE 書誌](https://www.athene-center.de/forschung/publikationen/developing-and-testing-a-visual-hash-scheme-1818); [プレプリント](https://huelsing.net/wordpress/wp-content/uploads/2013/05/haisa-visualhash.pdf)
- 同内容のジャーナル版 "Developing and testing SCoP – a visual hash scheme", Information Management & Computer Security, vol. 22, no. 4, pp. 382–392, 2014, DOI 10.1108/IMCS-11-2013-0082。上下に並べた2枚の画像比較で平均正答率97%。電子投票より https 証明書検証で有望と結論 — [Emerald](https://www.emerald.com/insight/content/doi/10.1108/IMCS-11-2013-0082/full/html)

**[P4] Dechand et al. 2016(テキスト側の基準)**
- Sergej Dechand, Dominik Schürmann, Karoline Busse, Yasemin Acar, Sascha Fahl, Matthew Smith, "An Empirical Study of Textual Key-Fingerprint Representations", 25th USENIX Security Symposium (2016, Austin), pp. 193–208。1,047人で6種のテキスト表現を比較。16進表現は部分プリイメージ攻撃に他方式より弱く、文ベースが最高の攻撃検知率と主観評価、言語依存が不可なら数字表現が16進より良いと結論。視覚フィンガープリントは対象外(ハードウェア支援不要で同期・非同期の両方で使えるテキストに限定)。確認状況: 確認済 — [USENIX](https://www.usenix.org/conference/usenixsecurity16/technical-sessions/presentation/dechand); [PDF](https://ibr.cs.tu-bs.de/papers/schuermann-usenix2016.pdf?lang=en%29)

**[P5] Tan et al. 2017**
- Joshua Tan, Lujo Bauer, Joseph Bonneau, Lorrie Faith Cranor, Jeremy Thomas, Blase Ur, "Can Unicorns Help Users Compare Crypto Key Fingerprints?", CHI 2017 (Denver, 5月6–11日), DOI 10.1145/3025453.3025733。661人の被験者間実験で、16進文字列・ASCII アート(OpenSSH randomart)・ランダム生成のユニコーン画像など8種の表現を、現実的な条件と模擬攻撃のもとで比較。compare-and-select(候補リストから一致するものを選ぶ)は見逃しが多く使用を強く非推奨。グラフィカル表現は直感的で速いが成績は方式により異なる。16進以外のテキスト表現は特にユーザビリティ面で有望。確認状況: 確認済(方式別の見逃し率は未取得) — [ACM DL](https://dl.acm.org/doi/10.1145/3025453.3025733); [著者版 PDF](https://users.ece.cmu.edu/~lbauer/papers/2017/chi2017-fingerprints-author.pdf); [著者版 PDF 2](https://joshktan.com/papers/chi17.pdf)

**[P6] Livsey et al. 2021(単語ベースの視覚比較 vs 口頭比較)**
- Lee Livsey, Helen Petrie, Siamak F. Shahandashti, Aidan Fray, "Performance and Usability of Visual and Verbal Verification of Word-based Key Fingerprints", HAISA 2021 (IFIP AICT vol. 613), pp. 199–210, arXiv:2106.01131。62人で単語ベースのフィンガープリントを目視比較と口頭比較で評価。目視は非セキュリティ重大エラーをより多く検出し確信度も高い。口頭は容易で精神的負荷が低いと評価。学習スタイルの影響は限定的。確認状況: 確認済 — [arXiv](https://arxiv.org/pdf/2106.01131); [White Rose](https://eprints.whiterose.ac.uk/174948)
- 発展版として Lee Livsey の博士論文(University of York, 2023)があり、目視検証のほうが効率的でユーザビリティが高いと報告 — [White Rose eTheses](https://etheses.whiterose.ac.uk/33714)

**[P7] Turner, Shahandashti, Petrie 2023(長さの影響)**
- Turner, Shahandashti, Petrie, "The Effect of Length on Key Fingerprint Verification Security and Usability", ARES 2023, arXiv:2306.04574。162人で数字フィンガープリントの長さが比較時間と誤りに与える影響を調査。Signal / WhatsApp の鍵フィンガープリントは意図より相当低いセキュリティしか提供しないと報告。先行研究の整理として「英数字・数字表現のほうが概して主観的ユーザビリティ・速度・精度が良い」と記述。確認状況: 題名・会議・年は確認済。著者のフルネームは未確認 — [arXiv](https://arxiv.org/html/2306.04574v2); [White Rose 受理稿](https://eprints.whiterose.ac.uk/200111/8/The_Effect_of_Length_on_Key_Fingerprint_Verification_Security_and_Usability_Accepted_Manuscript.pdf)

### Inferences
- 「画像は直感的で速い」(Tan 2017)と「英数字・数字のほうが概して良い」(Turner 2023 の先行研究整理)は読み方が食い違う。Tan 2017 自体が「グラフィカルは方式ごとに成績が違う」としているので、矛盾というより「視覚方式一般」ではなく個別方式ごとに評価すべき、という含意と読める。
- Olembo らの「30ビット超は区別困難」という前提と CLPS の60ビット、後述 CEAL の123ビットを並べると、視覚方式の設計目標は「人が確実に区別できるビット数の拡大」に移ってきた。

### Gaps
- Tan et al. 2017 の方式別・設定別の攻撃見逃し率(OpenSSH randomart, unicorn, vash それぞれの数値)と攻撃強度の設定は、本文を取得できず未確認。
- Hsiao et al. 2009 の方式別正答率、参加者数の正確な値、色覚に関する記述の有無は未確認。
- Perrig & Song 1999 の正式な掲載先は検索で裏付けられなかった。
- 「identicon」(Don Park 型の対称ブロック図形)という名前そのものを対象にした比較ユーザスタディは見つからなかった。

## 2. identicon・視覚ハッシュへの攻撃や衝突・部分プリイメージ耐性を分析した論文は何か

### Takeaway
査読付きで視覚フィンガープリントへの攻撃を定量評価したものは Azimpourkivi et al. (USENIX Security 2020, CEAL) が最も明確で、OpenSSH randomart については Loss らの非査読解析「The drunken bishop」が実質的に唯一の専用文献。identicon / Blockies そのものの衝突・類似画像生成を扱った査読論文は見つからず、実務者のブログ実証にとどまる。

### Cited Findings

**[P8] Azimpourkivi, Topkara, Carbunar 2020(CEAL)**
- Mozhgan Azimpourkivi, Umut Topkara, Bogdan Carbunar, "Human Distinguishable Visual Key Fingerprints", 29th USENIX Security Symposium (2020年8月), pp. 2237–2254。任意の公開文字列に対する視覚フィンガープリント生成器を構築する仕組み CEAL を提案。人の知覚限界を考慮し、異なる鍵に人が見分けられない画像が割り当てられないよう生成器を学習。自然風景画像の生成ネットワークで123ビットのエントロピーを符号化。931人が3,996組の画像ペアをラベル付け。4億200万組の攻撃画像ペアでの実験で、最良のプリイメージ攻撃の成功率は最大0.0002%。生成器は67MB、ラップトップで1枚約2.3秒。用途として SSH・OpenPGP・E2EE アプリの手動鍵検証、フィッシングや Bitcoin クリップボード攻撃の検出、デバイスペアリングを挙げる。確認状況: 確認済 — [USENIX](https://www.usenix.org/conference/usenixsecurity20/presentation/azimpourkivi); [本文 PDF](https://www.cs.fiu.edu/~carbunar/ceal.pdf); [スライド](https://usenix.org/system/files/sec20_slides_azimpourkivi.pdf)

**[P9] Loss, Limmer, von Gernler(OpenSSH randomart 解析)**
- Dirk Loss, Tobias Limmer, Alexander von Gernler, "The drunken bishop: An analysis of the OpenSSH fingerprint visualization algorithm"。OpenSSH 5.1 で導入された randomart(17×9 の盤面中央からビショップが動き、訪問回数を文字に対応させる)のアルゴリズムを解説。二次情報によれば、異なるフィンガープリント間の衝突頻度と、似て見える randomart の元ハッシュ値がどれだけ異なるかを分析している。確認状況: 題名・著者は確認済。発行年(2009年とされる)と査読の有無、衝突に関する具体的数値は未確認。学会発表ではなく自主公開の文書とみられる — [PDF](http://www.dirk-loss.de/sshvis/drunken_bishop.pdf); [解説ブログ](https://tylercipriani.com/blog/2017/09/26/ssh-key-fingerprints-identicons-and-ascii-art/); [二次情報のコメント](https://dev.to/shaiay/comment/7lk6)
- OpenSSH のリリース告知は randomart の根拠として Perrig & Song のハッシュ可視化論文を挙げている — [解説ブログ](https://tylercipriani.com/blog/2017/09/26/ssh-key-fingerprints-identicons-and-ascii-art/)

**[非学術] Blockies の類似画像総当たり**
- Austin Griffith の2018年の Medium 記事は、Ethereum アカウントを大量生成して Blockies に変換し、目標画像と色比較する「vanity blockie」マイナーを実装し、類似 identicon は攻撃者が容易に生成できると結論。査読論文ではなく実務者の実証 — [Medium](https://medium.com/@austin_48503/vanity-blockie-miner-for-ethereum-902fccf0a427)

**[周辺] 知覚ハッシュへの衝突攻撃(identicon ではない)**
- "Adversarial collision attacks on image hashing functions"(arXiv:2011.09473)と "Black-box Collision Attacks on Widely Deployed Perceptual Hash Functions"(IACR ePrint 2024/1869、PhotoDNA を対象)は画像の知覚ハッシュへの衝突攻撃を扱う。対象は「画像→ハッシュ」で、identicon の「ハッシュ→画像」とは逆方向。著者名は未確認 — [arXiv](https://arxiv.org/pdf/2011.09473); [ePrint](https://eprint.iacr.org/2024/1869)

### Inferences
- 「部分プリイメージ攻撃」の脅威モデルは Dechand 2016(テキスト)と Tan 2017 で確立され、CEAL 2020 が視覚方式に持ち込んだ形になっている。identicon 系(Don Park 型、GitHub 型、Blockies、Jazzicon)に同じ枠組みを当てた査読論文が見当たらないこと自体が研究上の空白といえる。
- Blockies は総当たりで似た画像が作れるという実証がある一方、学術的な定量化(必要計算量、人の見逃し率)はない。

### Gaps
- identicon 各方式のエントロピー、知覚的区別可能性、近似衝突の生成コストを分析した査読論文は、2回の拡張検索でも見つからなかった。
- Loss らの文書の衝突確率・到達可能な画像数などの数値は本文未取得のため不明。
- vash、unicorn、snowflake、WordPress 系 MonsterID / Wavatar などの個別方式に対する攻撃論文は確認できなかった。

## 3. セキュアメッセージングの認証セレモニー、ブロックチェーンのアドレス検証、デバイスペアリングでの視覚フィンガープリントを扱う研究は何か

### Takeaway
メッセージング分野では、表現形式以前に「セレモニーを見つけて完了できない」ことが主問題とされ、画像コード(Telegram)は遠隔検証で SUS 45.53 と低評価。ブロックチェーン分野の学術研究はアドレスポイズニングの計測が中心で、identicon の防御効果を検証した研究は見つからなかった。デバイスペアリング分野では2007–2010年に画像比較を含む比較研究が集中している。

### Cited Findings

セキュアメッセージング

**[P10] Shirvanian, Saxena, George 2017**
- Maliheh Shirvanian, Nitesh Saxena, Jesvin James George, "On the Pitfalls of End-to-End Encrypted Communications: A Study of Remote Key-Fingerprint Verification", ACSAC 2017(12月), arXiv:1707.05285。実アプリに組み込まれた数字・画像などのコード表示と検証方法を、遠隔と近接の両設定で評価。指標は誤受理率(セキュリティ)と誤拒否率(ユーザビリティ)。遠隔設定では大半の方式がセキュリティ・ユーザビリティとも低く、近接設定より有意に悪い。Telegram の画像コード検証は遠隔で SUS 45.53、WhatsApp の数字コードは 53.78。確認状況: 確認済(方式別の誤受理率は未取得) — [arXiv](https://arxiv.org/pdf/1707.05285); [ar5iv](https://ar5iv.labs.arxiv.org/html/1707.05285)

**[P11] Vaziripour et al. 2017**
- Elham Vaziripour ほか、"Is that you, Alice? A Usability Study of the Authentication Ceremony of Secure Messaging Applications", SOUPS 2017 (Santa Clara), pp. 29–47。36組のペアで WhatsApp, Viber, Facebook Messenger を調査。認証セレモニーを見つけて完了できた割合は、第1段階平均14%から、説明を加えた第2段階で79%に上昇(Viber は96%)。所要時間は実用上長すぎる。確認状況: 確認済(共著者の全氏名は未確認) — [USENIX](https://www.usenix.org/conference/soups2017/technical-sessions/presentation/vaziripour); [著者 PDF](https://zappala.byu.edu/pubs/alice-soups-2017-corrected.pdf)

**[P12] Herzberg & Leibowitz らの一連の研究**
- Herzberg と Leibowitz による WhatsApp, Viber, Telegram, Signal の調査は、大半のユーザが初回認証でも鍵リセット後でも正しく認証できなかったと報告(この調査の題名は検索結果では確認できず未確認) — [Alatawi & Saxena SoK](https://nsaxena.engr.tamu.edu/wp-content/uploads/sites/238/2023/10/3558482.3581773.pdf)
- "Secure Messaging Authentication Ceremonies Are Broken", IEEE Security & Privacy 誌、2020年12月、DOI 10.1109/MSEC.2020.3039727。乗っ取られたサーバに対しては手動の認証セレモニーを完了しない限り脆弱と主張。著者は出典で食い違いあり: 記事冒頭は Amir Herzberg, Hemi Leibowitz の2名、Bar-Ilan 大学リポジトリは Herzberg, Leibowitz, Kent Seamons, Elham Vaziripour, Justin Wu, Daniel Zappala の6名 — [Bar-Ilan リポジトリ](https://cris.biu.ac.il/en/publications/secure-messaging-authentication-ceremonies-are-broken/); [NSF PAR](https://par.nsf.gov/servlets/purl/10286303)
- 同記事の抄録では、Telegram のテキストチャットの検証は4つの絵文字または 8×8 画像で表現できると説明(二次スニペット)— [ResearchGate](https://www.researchgate.net/publication/346777625_Secure_Messaging_Authentication_Ceremonies_Are_Broken)

**[P13] Alatawi & Saxena 2023(SoK)**
- Mashari Alatawi, Nitesh Saxena, "SoK: An Analysis of End-to-End Encryption and Authentication Ceremonies in Secure Messaging Systems", ACM WiSec '23 (Guildford, 2023年5月29日–6月1日), DOI 10.1145/3558482.3581773。E2EE と認証セレモニーの体系化。別の調査として「参加者は認証の必要性を知らず、依頼されても56.5%が認証できなかった」との結果を紹介。符号化のレビューとして、単語・文ベースは16進・英数字・数字より攻撃に強くユーザビリティ評価も高いと整理。確認状況: 確認済 — [PDF](https://nsaxena.engr.tamu.edu/wp-content/uploads/sites/238/2023/10/3558482.3581773.pdf)

**[P14] Fassl & Krombholz 2023 ほか**
- "Why I Can't Authenticate — Understanding the Low Adoption of Authentication Ceremonies with Autoethnography", CHI 2023, DOI 10.1145/3544548.3581508。認証セレモニーが普及しない理由をオートエスノグラフィで分析。Telegram 通話では相手と絵文字の組を比較する点や、Telegram での再認証の問題に言及。確認状況: 題名・会議・DOI は確認済。著者名は検索結果に出ず未確認 — [ACM DL](https://dl.acm.org/doi/10.1145/3544548.3581508); [CISPA](https://publications.cispa.saarland/3895/1/Why_I_Can_t_Authenticate__Understanding_the_Low_Adoption_of_Authentication_Ceremonies_with_Autoethnography__CHI_2023.pdf)
- Matthias Fassl, "Usable Authentication Ceremonies in Secure Instant Messaging", Diplomarbeit, TU Wien, 2018。ユーザは自衛に必要な認証セレモニーの存在を知らなかったと報告 — [TU Wien](https://repositum.tuwien.at/bitstream/20.500.12708/1817/2/Fassl%20Matthias%20-%202018%20-%20Usable%20authentication%20ceremonies%20in%20secure%20instant...pdf)
- Vaziripour ほか(BYU)、"I Don't Even Have to Bother Them! Using Social Media to Automate the Authentication Ceremony in Secure Messaging", CHI 2019。Signal でのソーシャル認証による自動化。確認状況: 題名・年・会議は確認済、詳細結果は未取得 — [著者 PDF](https://zappala.byu.edu/pubs/social-auth-chi-2019.pdf)
- Maximilian Häring ほか、"Can Johnny be a whistleblower?", SOUPS 2024。Signal のソーシャル認証のユーザスタディ。確認状況: 副題と結果は未確認 — [USENIX](https://usenix.org/conference/soups2024/presentation/haring)

ブロックチェーンのアドレス検証

**[P15] Guan & Li 2024**
- Shixuan Guan, Kai Li, "Characterizing Ethereum Address Poisoning Attack", ACM CCS 2024。攻撃者は主に USDC・USDT 保有者を狙い、正規アドレスに酷似したフィッシングアドレスを使う。確認状況: 題名・著者・会議は確認済、数値は未取得 — [NSF PAR](https://par.nsf.gov/servlets/purl/10580433)

**[P16] Tsuchiya et al. 2025**
- Tsuchiya, Dong, Soska, Christin, "Blockchain Address Poisoning", USENIX Security 2025, arXiv:2501.16681。先頭と末尾の文字が一致する「そっくり」アドレスを生成する攻撃を計測。6,633件の被害で少なくとも8,380万ドルの損失。被害者は類似度が高い、または先に表示される偽アドレスを選びやすい。ある攻撃グループは GPU を使用。確認状況: 確認済(著者は姓のみ確認)— [USENIX](https://www.usenix.org/conference/usenixsecurity25/presentation/tsuchiya); [arXiv](https://arxiv.org/html/2501.16681v2)

**[P17] Guan & Li 2025**
- Shixuan Guan, Kai Li (Stevens Institute of Technology), "Ethereum Crypto Wallets under Address Poisoning: How Usable and Secure Are They?", arXiv:2508.12107(2025年8月16日投稿)。53の主要 Ethereum ウォレットにトークン型・ETH 型のポイズニングを模擬。フィッシングアドレスへの送金時に明示的な警告を出したのは3つだけ。identicon の評価は含まれない。確認状況: arXiv 版は確認済、査読付き掲載先は未確認 — [arXiv](https://arxiv.org/html/2508.12107v1)

**[P18] AuthSC 2020**
- "AuthSC: Mind the Gap between Web and Smart Contracts", arXiv:2004.14033。一部ウォレットが Blockies を使い、アドレスのすり替えに気づく手がかりを意図していること、ただしユーザが比較しなければ類似アドレスを作れる攻撃者は成功しうることに言及。確認状況: 題名と arXiv 番号のみ確認、著者・掲載先は未確認 — [arXiv](https://arxiv.org/pdf/2004.14033)

デバイスペアリング

**[P19] Uzun, Karvonen, Asokan 2007**
- "Usability Analysis of Secure Pairing Methods", Financial Cryptography and Data Security (FC'07) / Usable Security (USEC'07), pp. 307–324, 2007, DOI 10.1007/978-3-540-77366-5_29。ペアリング方式の比較ユーザビリティ評価。確認状況: 確認済(結果数値は未取得)— [Springer](https://rd.springer.com/chapter/10.1007/978-3-540-77366-5_29); [Aalto](https://research.aalto.fi/en/publications/usability-analysis-of-secure-pairing-method/)

**[P20] Kainda, Flechais, Roscoe 2009**
- "Usability and Security of Out-Of-Band Channels in Secure Device Pairing Protocols", SOUPS 2009 (Mountain View, 7月15–17日)。Uzun らの知見を発展させ、画像・メロディなどの符号化による compare-and-confirm やバーコードを含む方式を比較。提案方式の多くがユーザビリティとセキュリティのトレードオフを考慮していないと指摘。後年の論文によれば14方式を試験し、compare-and-confirm はセキュリティ失敗が起きうるため copy-and-enter を推奨(二次情報)。確認状況: 確認済(参加者数と画像比較の失敗率は未取得、著者順は出典で揺れあり)— [SOUPS PDF](https://cups.cs.cmu.edu/soups/2009/proceedings/a11-kainda.pdf); [Oxford](https://www.cs.ox.ac.uk/publications/publication3601-abstract.html); [SOUPS 2010 後続論文](https://cups.cs.cmu.edu/soups/2010/proceedings/a5_kainda.pdf)

**[P21] 関連するペアリング比較研究**
- Kobsa ほか、"Serial hook-ups: a comparative usability study of secure device pairing methods", SOUPS 2009。11種の主要方式を比較 — [SOUPS PDF](https://cups.cs.cmu.edu/soups/2009/proceedings/a10-kobsa.pdf)
- Kumar, Saxena, Tsudik, Uzun, "Caveat Emptor: A Comparative Study of Secure Device Pairing Methods", IEEE PerCom 2009。参考文献リスト上でのみ確認、内容は未確認 — [関連 PDF](https://nsaxena.engr.tamu.edu/wp-content/uploads/sites/238/2019/12/kstu-pmc.pdf)
- Lin ほか(Perrig を含む)、"SPATE: small-group PKI-less authenticated trust establishment", MobiSys 2009。携帯端末と対面のやり取りで信頼を確立するプリミティブ。Hsiao 2009 が評価した T-Flag の出典とされるが、その対応は検索では確認できず — [DBLP MobiSys 2009](https://dblp.uni-trier.de/db/conf/mobisys/mobisys2009.html)

### Inferences
- メッセージング研究の重心は2017年頃を境に「どの表現が比較しやすいか」から「そもそもセレモニーに到達させる、あるいは自動化する」に移っている。視覚表現の改良だけでは実利用の安全性は上がりにくい、という含意。
- アドレスポイズニングの実被害(8,380万ドル以上)は、先頭・末尾数文字だけを見る人間の比較習慣を突くもので、Dechand / Tan の部分プリイメージ脅威モデルが現実化した例と位置づけられる。identicon がこれを防ぐか悪化させるかは実証されていない。

### Gaps
- Signal の安全番号、WhatsApp の QR / 60桁コード、Threema の検証レベル表示を視覚表現として評価した専用論文は確認できなかった(Threema は検索結果に現れず)。
- Telegram の絵文字フィンガープリントや Matrix の絵文字 SAS を対象にしたユーザスタディは、2回の検索で見つからなかった。
- Blockies / Jazzicon のユーザビリティや偽装耐性を検証した査読付きユーザスタディは見つからなかった。ウォレットベンダの「identicon は入力ミスを減らす」という主張は製品説明であり検証結果ではない — [AirGap](https://support.airgap.it/airgap-wallet/identicons)
- "Action Needed! Helping Users Find and Complete the Authentication Ceremony in Signal"(SOUPS 2018 とされる)は検索で裏付けが取れず、未確認のため一覧から除外。

## 4. 2018–2026年の新しい研究(絵文字、色覚アクセシビリティ、機械生成・深層学習)は何があるか

### Takeaway
深層学習による視覚フィンガープリントは CEAL (2020) が確認できた唯一の主要成果。絵文字フィンガープリントと色覚アクセシビリティについては、鍵検証文脈の査読論文を確認できなかった。2023年以降は長さ・口頭比較・セレモニー自動化・アドレスポイズニングに研究が広がっている。

### Cited Findings
- 2020: CEAL — 生成ネットワークで123ビットを風景画像に符号化、プリイメージ攻撃成功率は最大0.0002%([P8] 参照)— [USENIX](https://www.usenix.org/conference/usenixsecurity20/presentation/azimpourkivi)
- 2021: 単語ベースの目視 vs 口頭比較、62人([P6] 参照)— [arXiv](https://arxiv.org/pdf/2106.01131)
- 2023: 数字フィンガープリントの長さの影響、162人([P7] 参照)— [arXiv](https://arxiv.org/html/2306.04574v2)
- 2023: 認証セレモニーの SoK([P13])と CHI 2023 のオートエスノグラフィ([P14])— [SoK PDF](https://nsaxena.engr.tamu.edu/wp-content/uploads/sites/238/2023/10/3558482.3581773.pdf); [ACM DL](https://dl.acm.org/doi/10.1145/3544548.3581508)
- 2024–2025: アドレスポイズニングの計測研究([P15][P16][P17])— [USENIX](https://www.usenix.org/conference/usenixsecurity25/presentation/tsuchiya); [arXiv](https://arxiv.org/html/2508.12107v1)
- 2026: "Stress Testing Social Media Authentication Ceremonies of End-to-End Encrypted Messaging with Ephemeral Fake Accounts", arXiv:2611.36380。相手の公開アイデンティティを模倣する短命の偽アカウント攻撃を実装し、統制実験で参加者は93.33%の試行で攻撃者のアイデンティティを受け入れた。確認状況: 題名・arXiv 番号・数値はスニペットで確認、著者と査読状況は未確認 — [arXiv](https://arxiv.org/pdf/2611.36380)
- 2026: "DKVE: Decentralized Key Validation for End-to-End Encrypted Messaging", arXiv:2606.26486。検索結果の一覧に題名と番号のみ出現。内容・著者は未確認 — [arXiv](https://arxiv.org/pdf/2606.26486)
- 2026: "'What I Sign Is Not What I See': Towards Explainable and Trustworthy Cryptocurrency Wallet Signatures", arXiv:2601.16751, N=128。ウォレット署名の説明に関する研究で、identicon は評価していない — [arXiv](https://arxiv.org/abs/2601.16751)
- 絵文字関連で見つかったのは認証(パスワード・PIN 代替)用途のみ: Kraus ほかの "On the Use of Emojis in Mobile Authentication"(2017)と Seitz ほかの "The Bird is the Word: A Usability Evaluation of Emojis inside Text Passwords"(OzCHI 2017)。鍵フィンガープリント比較ではない — [Kraus PDF](https://www.uni-ulm.de/fileadmin/website_uni_ulm/iui.inst.100/institut/Papers/Prof_Weber/2017/kraus2017ontheuseofemojis.pdf); [Seitz PDF](https://www.mmi.ifi.lmu.de/pubdb/publications/pub/seitz2017ozchi-emojipasswords/seitz2017ozchi-emojipasswords.pdf)

### Inferences
- 絵文字フィンガープリントは Telegram や Matrix で実運用されているのに、比較精度や攻撃耐性を測った査読研究が検索で出てこない。実装が研究に先行している領域とみられる。
- 色覚多様性は Perrig & Song 以来「人は色と形の識別が得意」という前提の裏面にあたるが、視覚フィンガープリントの文脈で正面から扱った論文は確認できなかった。CLPS が色に加えて模様と形を使うのは、色だけに依存しない設計の一例と解釈できる(論文がそう明言しているかは未確認)。

### Gaps
- 色覚特性を考慮した視覚ハッシュ・identicon の評価論文は、専用の検索でも見つからなかった。
- 絵文字による鍵フィンガープリント・SAS のユーザスタディは見つからなかった。
- CEAL 以降の深層学習・生成モデルによる視覚フィンガープリントの後続研究は確認できなかった(CEAL の被引用文献をたどる調査は未実施)。
- Perrig & Song 1999、Hsiao 2009、Tan 2017 の被引用リストを Google Scholar / Semantic Scholar で網羅的にたどる作業は、ページ取得ができなかったため実施できていない。網羅性は保証できない。
