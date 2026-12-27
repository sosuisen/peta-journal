# Identicon / 自動生成アバター・グリフの応用研究(鍵フィンガープリント検証以外:HCI・ソーシャルコンピューティング・情報可視化・ソフトウェアシステム)

調査上の注意(レポート執筆者向け)

- 調査日: 2026-12-27。Web 検索のみで確認した。このセッションでは arxiv.org / en.wikipedia.org / www.ieice.org などへの直接アクセス(本文取得)がネットワーク制限で失敗したため、**本文を開いて確認できた論文は 1 本もない**。以下の書誌はすべて検索結果のスニペット(出版社ページ・著者ページ・BibTeX・参考文献リスト等)による確認である。
- 各項目に「確認度」を付けた。**A** = 題名・著者・年・会議/誌が検索結果で一致して確認できた。**B** = 存在と題名は確認できたが、一部の書誌(著者順、DOI、ページ等)や identicon の扱いが未確認。
- 「中心度」= identicon(または決定論的・データ由来の生成アイコン)がその論文でどれだけ中心的か(主題 / 比較条件の一つ / 付随的利用)。
- 全体所見: 「identicon」という語そのものを主題に据えた査読付き HCI/CSCW/VIS 論文は、今回の検索ではほとんど見つからなかった。学術的な系譜は (1) Hash Visualization(Perrig & Song 1999)→ 認証・アンチフィッシング、(2) VisualIDs / Semanticons / Intelligent Icons(デスクトップのファイルアイコン)の 2 本で、Don Park の identicon(2007)と GitHub identicon(2013)は実務側の産物として、論文では主に「付随的に」登場する。

---

## Q1. HCI / ソーシャルコンピューティング:デフォルト・生成アバター(identicon, Gravatar default, GitHub identicon, MonsterID, Robohash, Wavatar)が知覚・アイデンティティ・匿名性・信頼・バイアス・コミュニティ行動に与える影響

### Takeaway
identicon を独立変数として扱った HCI/CSCW の実験研究は見つからなかった。確認できたのは、GitHub の identicon を「ジェンダー中立なプロフィール」の判定基準として使ったソフトウェア工学研究(Terrell et al. 2017)と、プルリクエスト審査でアバター画像がどれだけ見られているかを視線計測した研究(Ford et al. 2019)で、いずれも identicon は付随的である。

### Cited Findings

**[1] Terrell, J., Kofink, A., Middleton, J., Rainear, C., Murphy-Hill, E., Parnin, C., Stallings, J. (2017). "Gender differences and bias in open source: pull request acceptance of women versus men." PeerJ Computer Science 3:e111.** URL: https://peerj.com/articles/cs-111 (DOI は URL から 10.7717/peerj-cs.111 と推定。著者リスト全員分は検索結果では未確認で、記憶に基づく)
- 確認度: B(題名・誌・年は確認、著者全員と DOI は未確認) / 中心度: **付随的利用(ただし方法論上は重要)**
- GitHub アカウントを Google+ プロフィールとメールで突き合わせて性別を推定し、「プロフィールが identicon を使っている」ことをジェンダー中立プロフィールの判定条件の一つにした — [arXiv 2210.00139 内の記述](https://arxiv.org/pdf/2210.00139)
- 全体の受理率は女性 78.7%、男性 74.6% — [NC State News](https://news.ncsu.edu/2017/05/gender-bias-in-programming-2017/)
- プロジェクト外部者の場合、性別が識別可能な女性はジェンダー中立プロフィールの女性より受理率が 10.2% 低いと要約されている — [arXiv 2210.00139](https://arxiv.org/pdf/2210.00139)
- 注意: EurekAlert の記事は「識別可能な女性 58% 対 男性 61%」という別の数値を挙げており、どの部分集合の数値かは未確認 — [EurekAlert](https://www.eurekalert.org/news-releases/625913)
- 後続研究(同 arXiv 2210.00139、コードレビューにおけるジェンダーバイアス)は Terrell らが「画像サイズで identicon を検出した」と記述し、ジェンダー中立プロフィールの女性の受理オッズが高いという傾向を一部支持するが、データセット間で一様ではないと報告 — [arXiv 2210.00139](https://arxiv.org/pdf/2210.00139)(この後続論文の題名は "Code Reviews in Open Source Projects: How Do Gender Biases Affect Participation and Outcomes?"。著者・掲載誌は未確認、確認度 B)

**[2] Ford, D., Behroozi, M., Serebrenik, A., Parnin, C. (2019). "Beyond the Code Itself: How Programmers Really Look at Pull Requests." ICSE 2019, Software Engineering in Society track (ICSE-SEIS).** URL: https://www.microsoft.com/en-us/research/publication/beyond-the-code-itself-how-programmers-really-look-at-pull-requests/ ; PDF: https://par.nsf.gov/servlets/purl/10086703
- 確認度: A / 中心度: **付随的(アバター画像一般が対象。identicon を条件として分けたかは未確認)**
- 42 名のプログラマがプルリクエストを審査する様子を視線計測し、事前・事後アンケートと比較 — [NSF PAR](https://par.nsf.gov/biblio/10086703)
- 注視はコード(57%)に次いで補助的な技術シグナル(32%)に向けられ、アバター画像などの社会的シグナルは本人が思い出すよりも多く注視されていた — [Microsoft Research](https://www.microsoft.com/en-us/research/publication/beyond-the-code-itself-how-programmers-really-look-at-pull-requests/)

**[3] Wertz(博士論文, Boston University)/ 関連論文 "Proteus meets Eris? Understanding the influence of pseudonymous self-representation on instant messenger discussions."** URL: https://open.bu.edu/items/69953134-33dc-45bb-aad5-7741ab8c4820
- 確認度: B(著者フルネーム・年・掲載先は未確認) / 中心度: **関連研究(割り当てアバター。identicon かどうかは未確認)**
- 攻撃的/非攻撃的なユーザー名とアバターを割り当て、「アバター+ユーザー名」対「ユーザー名のみ」の 2x2 で小集団の政治的討議における攻撃性を測定 — [BU OpenBU](https://open.bu.edu/bitstream/handle/2144/45445/Wertz_bu_0017E_17821.pdf?sequence=8)

**実務側の一次資料(論文ではない)**
- GitHub は 2013 年 8 月、Gravatar を持たないユーザー向けに 5×5 ピクセルの identicon 自動生成を開始 — [GitHub Blog](https://github.blog/news-insights/company-news/identicons/)
- identicon は Don Park が 2007 年 1 月に考案し、IP アドレスのハッシュを可視化してプライバシーを保ちつつ投稿者を識別する用途だったとされる — [Wikipedia: Identicon](https://en.wikipedia.org/wiki/Identicon)

### Inferences
- identicon は SE/CSCW 研究では「研究対象」ではなく「観測上の手がかり」(=本人が画像を設定していない、性別手がかりがない)として使われている。Terrell らの使い方は「identicon = 属性情報を漏らさないアバター」という性質を事実上利用したものと言える。
- 「デフォルト identicon のままのユーザーは信頼されにくいか」という問いには、ブログ等の意見記事はあるが、今回見つかった範囲に査読付きの実証研究はない。

### Gaps
- Stack Overflow / Wikipedia / 匿名掲示板で identicon・Gravatar デフォルト画像の効果を直接検証した論文は見つからなかった(検索 3 回)。
- MonsterID / Wavatar / Robohash / unicornify を名指しで扱う学術論文は見つからなかった。実験の刺激として Robohash を使う論文は存在しそうだが、方法節まで検索できず未確認。
- ACM DL / Google Scholar の全文検索("identicon" を本文に含む CHI/CSCW 論文)は実施できていない。

---

## Q2. 情報可視化:ハッシュ由来・データ由来のグリフ/アイコンによるデータ項目の識別(VisualIDs, Semanticons, Intelligent Icons ほか)

### Takeaway
この分野の中核は 2004〜2006 年の 3 本(VisualIDs, Semanticons, Intelligent Icons)で、いずれもファイルアイコンの自動生成を扱う。VisualIDs は「識別子のハッシュ由来で内容と無関係」、Semanticons と Intelligent Icons は「内容由来」という対立軸がある。IEEE VIS / TVCG / EuroVis で identicon を主題とする論文は見つからなかった。

### Cited Findings

**[4] Lewis, J. P., Rosenholtz, R., Fong, N., Neumann, U. (2004). "VisualIDs: automatic distinctive icons for desktop interfaces." ACM Transactions on Graphics 23(3) (Proc. SIGGRAPH 2004).** DOI: 10.1145/1015706.1015739 ; PDF: https://scribblethink.org/Work/visualids.pdf
- 確認度: A / 中心度: **主題**(identicon の直接の学術的先行例)
- ファイルの空間配置だけでは視覚的再認が働かないとして、個々のファイルに固有の外観を自動生成する「VisualIDs」を提案。ユーザーは気に入らなければ差し替えられる — [SIGGRAPH History Archive](https://history.siggraph.org/?p=116174)
- 外観は内容や意味を反映する必要はなく、作業集合の中での探索を速くすることが目的、という立場 — [プロジェクトページ](https://scribblethink.org/Work/VisualIDs/visualids.html)
- アイコンはデータ識別子のハッシュから生成されるため、内容との関係を持たない — [Wikipedia: Distinguishable interfaces](https://en.wikipedia.org/wiki/Distinguishable_interfaces)
- 補足資料あり — [Supplement PDF](https://scribblethink.org/Work/VisualIDs/visualids_supplement.pdf)

**[5] Setlur, V., Albrecht-Buehler, C., Gooch, A., Rossoff, S., Gooch, B. (2005). "Semanticons: Visual Metaphors as File Icons." Computer Graphics Forum 24(3) (Proc. Eurographics 2005), pp. 647–656.** DOI: 10.1111/j.1467-8659.2005.00889.x ; URL: https://diglib.eg.org/handle/10.2312/CGF.v24i3pp647-656 ; PDF: https://users.cs.northwestern.edu/~ago820/semanticons.pdf
- 確認度: A / 中心度: **主題**(ただしハッシュ由来ではなく内容由来の生成アイコン。VisualIDs の対案)
- ファイル名・場所・内容を解析して画像データベースから関連画像を検索し、非写実的レンダリングで様式化してアイコンにする — [Wikipedia: Distinguishable interfaces](https://en.wikipedia.org/wiki/Distinguishable_interfaces)
- 2 つの心理物理実験で、視覚探索課題でのファイル発見時間が短縮し、記憶課題の成績が向上したと報告 — [Eurographics Digital Library](https://diglib.eg.org/handle/10.2312/CGF.v24i3pp647-656)

**[6] Keogh, E., Wei, L., Xi, X., Lonardi, S., Shieh, J., Sirowy, S. (2006). "Intelligent Icons: Integrating Lite-Weight Data Mining and Visualization into GUI Operating Systems." Proc. IEEE ICDM 2006, pp. 912–916.** BibTeX: https://www.cs.ucr.edu/~stelo/bibitems/KWXLSS06.bib
- 確認度: A(著者順は UCR の BibTeX による。ICDM 予稿集での順序は未照合) / 中心度: **主題**(内容由来の自動生成アイコン)
- 標準のファイルアイコンを、ファイル内容を原理的に反映する自動生成アイコンに置き換える。アイコン群を一覧することで予期しない発見が起きやすくなると主張 — [J.UCS 版の抄録](https://www.jucs.org/jucs_11_11/integrating_lite_weight_but.html)
- DNA、テキスト、心電図、スペースシャトルのテレメトリで有用性を示した — [J.UCS 版の抄録](https://www.jucs.org/jucs_11_11/integrating_lite_weight_but.html)

**[7] Wei, L., Keogh, E., Xi, X., Lonardi, S. (2005). "Integrating Lite-Weight but Ubiquitous Data Mining into GUI Operating Systems." Journal of Universal Computer Science 11(11), pp. 1820–1834.** DOI: 10.3217/jucs-011-11-1820 ; URL: https://www.jucs.org/jucs_11_11/integrating_lite_weight_but.html
- 確認度: A / 中心度: **主題**([6] のジャーナル先行版)
- 書誌(巻号・ページ・DOI)— [J.UCS](https://lib.jucs.org/article_preview.php?id=28506)

**系譜に関する記述**
- 「データ識別子のハッシュから視覚アイコンを作る」という発想は学術側の VisualIDs / Semanticons に先に現れ、その後 Web コミュニティが identicon として急速に採用した、と整理されている — [Wikipedia: Distinguishable interfaces](https://en.wikipedia.org/wiki/Distinguishable_interfaces)
- ハッシュ可視化は、人間の前注意的視覚処理(形・色・位置)を利用して対象を素早く見分けるための視覚的識別子を作る技術、と説明される(技術ブログ)— [barro.github.io](https://barro.github.io/2018/02/avatars-identicons-and-hash-visualization)

### Inferences
- 「内容と無関係なハッシュ由来(VisualIDs → identicon)」対「内容由来(Semanticons, Intelligent Icons)」という軸で整理すると、identicon は前者の最も単純な実装と位置づけられる。
- VisualIDs の「意味を持たなくても、固有で安定していれば探索に役立つ」という主張は、identicon の設計根拠としてそのまま引用できる。

### Gaps
- IEEE VIS / TVCG / EuroVis で identicon・ハッシュグリフを扱う論文は検索で見つからなかった。コミットログ、データセットのバージョン、IP アドレス/ネットワークログの可視化に identicon を使った論文も未発見。
- 検索に現れた arXiv 2107.09015 と 2403.05594 は identicon 関連の可能性があるが、arxiv.org にアクセスできず内容未確認(題名も不明)。
- color-hash(文字列→色)系の学術論文は未調査。
- VisualIDs のユーザー実験の具体的な数値は本文未取得のため記載していない。

---

## Q3. プライバシー:Gravatar ハッシュの非匿名化、IP アドレス・メールハッシュ由来 identicon からの情報漏洩

### Takeaway
Gravatar の MD5 メールハッシュ逆引きは、査読付き論文ではなくカンファレンストーク(Bongard, PasswordsCon 2013)とブログ、漏洩報告で記録されている。査読付き論文として確認できたのは、ハッシュ化メールアドレス一般の再識別を扱う周辺研究のみである。

### Cited Findings

**[8] Bongard, D. (2013). "De-anonymizing Members of French Political Forums." PasswordsCon 2013 (Las Vegas) 発表スライド。** URL: https://es.slideshare.net/ketaman/deanonymizing-members-of-french-political-forums-passwords13
- 確認度: B(発表題名はスライド URL から。査読付き論文ではない) / 中心度: **主題(Gravatar ハッシュ)**
- Gravatar ハッシュの 45% をメールアドレスに逆引きできることを実演 — [Wordfence](https://www.wordfence.com/blog/2016/12/gravatar-advisory-protect-email-address-identity/)
- スライドは 2008 年の先行事例(developer.it の Abell が stackoverflow.com ユーザー 8 万人のうち 10% のメールアドレスを復元)を引用 — [SlideShare](https://es.slideshare.net/ketaman/deanonymizing-members-of-french-political-forums-passwords13)

**[9] Reardon, Egelman, Bamberger, McGrane. Yale Journal of Law & Technology 28, p. 432 掲載論文(題名未確認)。** URL: https://yjolt.org/sites/default/files/reardonegelmanbambergermcgrane_28yalejltech432.pdf
- 確認度: B(著者姓と誌・巻は URL から。題名・年は未確認) / 中心度: **周辺(ハッシュ化識別子一般。Gravatar 特化ではない)**
- レインボーテーブルを構築し、ハッシュ化されたメールアドレスの過半数を再識別したと報告 — [Yale JOLT PDF](https://yjolt.org/sites/default/files/reardonegelmanbambergermcgrane_28yalejltech432.pdf)

**グレー文献・事例**
- Gravatar はメールアドレスの素の MD5(サイトごとの秘密値なし)を検索キーに使うため、一般的なメールドメインを付けた総当たりで逆引きできる — [r1ch.net "Gravatar Considered Harmful"](https://r1ch.net/blog/gravatar-considered-harmful)
- Gravatar プロフィールを持たないユーザーでも、サービスを組み込んだサイトの HTML にメールハッシュが露出する。Stack Overflow は主要な利用サイトの一つ — [Wordfence](https://www.wordfence.com/blog/2016/12/gravatar-advisory-protect-email-address-identity/)
- 指摘後、Stack Overflow は Gravatar アカウントを持たないメールについて別方式のソルト付きハッシュに切り替えたとされる — [r1ch.net](https://r1ch.net/blog/gravatar-considered-harmful)
- 2020 年 10 月にスクレイピング手法が公開され、1 億 6700 万件の名前・ユーザー名・MD5 ハッシュが収集・流通し、うち 1 億 1400 万件のハッシュが解読された — [Have I Been Pwned](https://haveibeenpwned.com/breach/gravatar)
- ハッシュをソルト化すれば解決するが、アバター提供者と Web アプリの間でソルトを共有秘密にする必要がある — [Libravatar bug #1248456](https://bugs.launchpad.net/libravatar/+bug/1248456)
- メールハッシュからアドレスを復元する商用サービスが 1 件 0.04 ドルで存在する — [Princeton CITP blog](https://blog.citp.princeton.edu/2018/04/09/four-cents-to-deanonymize-companies-reverse-hashed-email-addresses/)
- IP アドレス由来 identicon について、約 40 億の IPv4 アドレスを列挙してハッシュを照合できる(秘密ソルトがなければ)という指摘があるが、Wikipedia のトークページ上の議論で、確立した研究結果ではない — [Wikipedia Talk: Identicon](https://en.wikipedia.com/wiki/Talk:Identicon)

### Inferences
- identicon 画像そのものからの逆算というより、「入力空間が小さい(IPv4、メールアドレス)識別子のソルトなしハッシュ」が問題の本質で、Gravatar の事例は identicon 一般の設計上の教訓(ソルト、入力空間の大きさ)として使える。

### Gaps
- Gravatar の非匿名化を扱う査読付き論文(USENIX / PETS / WWW 等)は見つからなかった。
- identicon 画像から元ハッシュ・元 IP をどの程度復元できるかを定量化した論文は見つからなかった。

---

## Q4. アンチフィッシング/サイト同一性表示、パスワード視覚ハッシュ、ブロックチェーンウォレット、P2P・分散 ID、抽象生成画像の記憶・再認研究

### Takeaway
ハッシュ可視化(Perrig & Song 1999)から派生した Random Art は、Déjà Vu(認証)と Dynamic Security Skins(サーバ認証・アンチフィッシング)という 2 本の著名な応用論文を生んだ。一方、ウォレットのアドレス identicon(Blockies 等)と、パスワード入力の視覚ハッシュ(Chroma-Hash, HashMask)については、有効性を検証した査読付きユーザー研究は見つからなかった。

### Cited Findings

**[10] Perrig, A., Song, D. (1999). "Hash Visualization: a New Technique to improve Real-World Security." International Workshop on Cryptographic Techniques and E-Commerce (CrypTEC '99).**
- 確認度: B(題名・著者・年・会議は Wikipedia の引用による。URL/DOI 未確認) / 中心度: **主題**(identicon 系統の起源。鍵検証が主用途のため他の担当と重複する可能性あり)
- Don Park の identicon に先立って同様の手法を記述しており、SSH 鍵の random art として広く使われた — [Wikipedia: Identicon](https://en.wikipedia.org/wiki/Identicon)

**[11] Dhamija, R., Perrig, A. (2000). "Déjà Vu: A User Study Using Images for Authentication." Proc. 9th USENIX Security Symposium, pp. 45–58.** URL: https://www.usenix.org/legacy/events/sec00/dhamija.html ; PDF: https://static.usenix.org/events/sec2000/full_papers/dhamija/dhamija.pdf
- 確認度: A / 中心度: **主題**(抽象生成画像=Random Art の再認)
- 以前に見た画像を再認できるかどうかでユーザーを認証する方式。正確な想起を要するパスワード/PIN より信頼性が高く使いやすいと主張 — [USENIX](https://www.usenix.org/legacy/events/sec00/dhamija.html)
- ユーザー実験では参加者の 90% が Déjà Vu で認証に成功し、パスワード/PIN では約 70% だった — [USENIX](https://www.usenix.org/legacy/events/sec00/dhamija.html)
- キーワードに "hash visualization" を含む — [USENIX 全文 HTML](https://www.usenix.org/legacy/events/sec00/full_papers/dhamija/dhamija_html/index.html)

**[12] Dhamija, R. (2000). "Hash Visualization in User Authentication." CHI 2000 Extended Abstracts (short paper).**
- 確認度: B(Dhamija & Tygar "Phish and HIPs" の参考文献リストでのみ確認。ページ・DOI 未確認) / 中心度: **主題**
- 参考文献として列挙されている — ["Phish and HIPs" PDF](https://www.cs.berkeley.edu/~tygar/papers/Phishing/Phish_and_HIPs.pdf)

**[13] Dhamija, R., Tygar, J. D. (2005). "The Battle Against Phishing: Dynamic Security Skins." Proc. SOUPS 2005, pp. 77–88.** PDF: https://people.eecs.berkeley.edu/~tygar/papers/Phishing/Battle_against_phishing.pdf ; 書誌: https://researchr.org/publication/DhamijaT05
- 確認度: A(DOI は未確認) / 中心度: **主要な設計要素**(取引ごとに生成される抽象画像=視覚ハッシュ)
- リモート Web サーバが、人間に検証しやすく攻撃者に偽装しにくい形で自らの正当性を証明する方式。サーバがユーザーごと・トランザクションごとに抽象画像を生成し、ブラウザウィンドウの外観(スキン)をカスタマイズする。目的はユーザー認証ではなくサーバ認証 — [著者 PDF](https://people.eecs.berkeley.edu/~tygar/papers/Phishing/Battle_against_phishing.pdf)

**[14] Dhamija, R., Tygar, J. D. (2005). "Phish and HIPs: Human Interactive Proofs to Detect Phishing Attacks." HIP 2005, LNCS 3517.** DOI: 10.1007/11427896_9 ; PDF: https://www.cs.berkeley.edu/~tygar/papers/Phishing/Phish_and_HIPs.pdf
- 確認度: A / 中心度: **主要な設計要素**
- 理想的なアンチフィッシング HIP の 5 基準を挙げ、Dynamic Security Skins がそれを満たすと論じる — [著者 PDF](https://www.cs.berkeley.edu/~tygar/papers/Phishing/Phish_and_HIPs.pdf)

**[15] Tan, J., Bauer, L., Bonneau, J., Cranor, L. F., Thomas, J., Ur, B. (2017). "Can Unicorns Help Users Compare Crypto Key Fingerprints?" Proc. CHI 2017.** PDF: https://users.ece.cmu.edu/~lbauer/papers/2017/chi2017-fingerprints-author.pdf
- 確認度: A / 中心度: **比較条件の一つ**(生成ユニコーン画像などのグラフィカル表現。主題は鍵フィンガープリント比較なので本ノートの範囲外だが、生成アバターの識別性能の唯一に近い定量比較として記載)
- 8 種類の表現を比較し、グラフィカル表現は直感的で速いが性能にばらつきがあった。compare-and-select 方式は不一致の見逃しが多く推奨しないと結論 — [AMiner 抄録](https://aminer.org/pub/599c7b89601a182cd2745ac8/can-unicorns-help-users-compare-crypto-key-fingerprints)

**[16] Gallersdörfer, U., Matthes, F. (2020). "AuthSC: Mind the Gap between Web and Smart Contracts." arXiv:2004.14033.** URL: https://arxiv.org/abs/2004.14033
- 確認度: A(書誌) / 中心度: **付随的**(関連研究として Blockies に言及)
- Blockies を、アドレスから固有画像(identicon)を生成し、ユーザーがアドレスを識別し差し替えに気づけるようにするライブラリとして紹介。本論文の提案自体は TLS/SSL 証明書でスマートコントラクトをドメイン名に結びつける方式 — [arXiv PDF](https://arxiv.org/pdf/2004.14033)
- 注意: Blockies への言及は 1 回目の検索スニペットでは確認できたが、2 回目の検索では再確認できなかった。限界についての記述は途中で切れており未確認。

**[17] Ebel, J. (2021). "Augmenting the MetaMask-Wallet with Domain Name Based Authentication of Ethereum Accounts." 修士論文, Technical University of Munich(指導: F. Matthes, U. Gallersdörfer)。** PDF: https://wwwmatthes.in.tum.de/file/qhy6lg7d7sad/Sebis-Public-Website/-/Master-s-Thesis-Jonas-Ebel/210415_Jonas_EBEL_Master_Thesis.pdf
- 確認度: A(書誌) / 中心度: **不明〜付随的**(identicon を扱っているかは未確認。identicon の代替となるアドレス正当性確認手段の研究)
- 40 名の被験者内計画のユーザビリティ調査で、Ethereum アドレスの正当性を判断する能力が有意に向上したと報告 — [TUM sebis](https://www.cs.cit.tum.de/sebis/student-theses-guided-research/completed-theses-guided-research/2021/masters-thesis-jonas-ebel/)

**周辺(ウォレット・アドレス検証)**
- "Ethereum Crypto Wallets under Address Poisoning: How Usable and Secure Are They?"(arXiv:2508.12107, 2025)は 53 の Ethereum ウォレットを評価。類似アドレス攻撃が対象で、identicon の扱いは未確認(確認度 B、著者未確認)— [arXiv](https://arxiv.org/abs/2508.12107v1)
- EthClipper 論文(arXiv:2108.14004)は、改変アドレスの誤承認率がアドレスの視覚的類似度と強く相関するという小規模な人間実験を引用している(確認度 B)— [ar5iv](https://ar5iv.labs.arxiv.org/html/2108.14004)
- Stellar の identicon 実装は公開鍵の先頭 16 バイトのみを使うため、先頭バイトが同じアドレスは同じ identicon になるというトレードオフが開発者スレッドで議論されている(論文ではない)— [stellar-dev](https://groups.google.com/g/stellar-dev/c/kAqhpCMe96c)
- LifeHash は SHA-256 ダイジェストを 16×16 の種として Conway のライフゲームを走らせる視覚ハッシュで、Blockchain Commons が Object Identity Block の一部として提案(仕様・実装であり論文ではない)— [Blockchain Commons](https://developer.blockchaincommons.com/lifehash/)

**パスワード視覚ハッシュ**
- Firefox 拡張 "Visual Hashing" はパスワード欄の背景を、パスワードごとに固有の 4 色の列に変え、打ち間違いに気づけるようにする(ツールであり論文ではない)— [Mozilla Add-ons](https://addons.mozilla.org/en-GB/firefox/addon/visual-hashing-webext)
- "Unmasking the Security and Usability of Password Masking"(CCS 2024)は 600 名のログイン実験で 5 種のマスキング方式を比較し、マスキングは入力時間や打ち間違いの種類に有意な影響を与えなかったと報告。視覚ハッシュ条件を含むかは未確認(確認度 B、著者未確認)— [Georgia Tech](https://authenticationresearch.cc.gatech.edu/masking.html)
- 黒丸に加えて「直近 n 文字のハッシュを表す記号」を表示するマスキング方式を記述した Springer の章がある(題名・著者未確認、確認度 B)— [Springer](https://www.springermedizin.at/chapter/10.1007/978-3-030-22351-9_5)

### Inferences
- Random Art(Perrig & Song)→ Déjà Vu → Dynamic Security Skins は同一研究グループ(CMU/Berkeley)による連続した系譜で、「人間は抽象生成画像を再認できる」という Déjà Vu の結果が、identicon 的な視覚識別子の有効性を支える最も強い実証的根拠になっている。
- ウォレットの identicon は実装・ベンダー資料が先行しており、アドレスポイズニング研究が増えている一方で identicon の防御効果を測った査読付き研究は空白に見える。

### Gaps
- Chroma-Hash、HashMask を評価した査読付き論文は見つからなかった。
- Blockies / Jazzicon / MetaMask の identicon の有効性(アドレスポイズニング・クリップボード差し替えへの耐性)を測ったユーザー研究は見つからなかった。
- Secure Scuttlebutt / Briar / Tox など P2P・分散 ID システムで identicon を扱う学術論文は見つからなかった。
- Dynamic Security Skins のユーザー評価の数値は本文未取得のため記載していない。
- Hsiao et al. (2009) "A Study of User-Friendly Hash Comparison Schemes"(ACSAC)など、ハッシュ比較方式の比較研究は存在を記憶しているが、今回は検索で確認していないため一覧に含めていない(鍵フィンガープリント担当側の範囲と思われる)。

---

## Q5. 日本語文献(J-STAGE, IPSJ, CiNii; アイデンティコン, 自動生成アイコン, 自動生成アバター)

### Takeaway
日本語で「identicon」を題名に含む文献は FIT2025 の 1 件(名古屋工業大学)のみ確認できた。ただしそこでの「identicon-model」が Don Park 型のハッシュ由来 identicon を指すかは本文未確認で、別概念の可能性がある。

### Cited Findings

**[18] 安田隆哉, 佐久間拓人, 加藤昇平 (2025). 「identicon-modelアバタの個人嗜好性の分析」(Analysis of Personal Preferences Reflected in Identicon-Model Avatars). 第24回情報科学技術フォーラム (FIT2025), CJ-001.** PDF: https://www.ieice.org/publications/conference-FIT-DVDs/FIT2025/data/html/program/pdf/CJ-001.pdf
- 確認度: A(書誌。所属は名古屋工業大学と検索結果にあり) / 中心度: **主題(ただし "identicon-model" の定義は未確認)**
- identicon-model を用いたアバタ作成インタフェースの評価実験(前報)で各参加者に 6 体のアバタを作成させ、得られたアバタを分析して、インタフェースやパーツセットの条件をまたいで個人の嗜好・自己表象に一貫した傾向があるかを検証 — [FIT2025 CJ-001](https://www.ieice.org/publications/conference-FIT-DVDs/FIT2025/data/html/program/pdf/CJ-001.pdf)
- 「参加者がアバタを作成する」という記述から、ハッシュから決定論的に自動生成される identicon とは異なり、ユーザーが操作する生成モデルである可能性が高い(本文未確認)。前報 [2] の書誌も未確認。

**[19] 同グループ (2025). 「性格印象空間における自己表象キャラクターの分布傾向」. 第30回日本バーチャルリアリティ学会大会, 1F1-09.** PDF: https://conference.vrsj.org/ac2025/program/doc/1F1-09.pdf
- 確認度: B(著者が [18] と同一かは検索要約による。査読なし) / 中心度: **周辺**(identicon の語は確認できず)
- 髪型と髪色の組み合わせで生成したキャラクター画像を TIPI-J で印象評価して性格印象空間を構成し、自己表象アイコンの選択結果を対応づけて分析 — [VRSJ 2025](https://conference.vrsj.org/ac2025/program/doc/1F1-09.pdf)

**[20] "A Study on the Impression that the Default Profile Icon of the SNS Application Gives to User"(CiNii Research 収録。日本語題名・著者・年・掲載誌は未確認)。** URL: https://cir.nii.ac.jp/crid/1390001288151244288?lang=en
- 確認度: B(英語題名のみ確認) / 中心度: **主題(SNS のデフォルトプロフィールアイコンの印象。identicon かどうかは未確認)**
- 題名から、SNS アプリのデフォルトプロフィールアイコンがユーザーに与える印象を調べた研究 — [CiNii Research](https://cir.nii.ac.jp/crid/1390001288151244288?lang=en)

**周辺(歴史的)**
- 情報処理学会 全国大会 (1993) に "The Dynamic-Icon For the Purpose Of User Recognition" (1)(2) があり、モノクロ・カラー・実写の 3 種の動的アイコン試作と評価を報告。identicon とは無関係のアイコン認知研究 — [CiNii Research](https://cir.nii.ac.jp/crid/1050011097141136768)

### Inferences
- 日本語圏では identicon は主に技術ブログ(Zenn, Qiita 等)の実装記事として流通しており、学術文献での扱いは非常に薄い。

### Gaps
- J-STAGE / IPSJ 電子図書館 / CiNii のサイト内検索は直接実行できていない(Web 検索経由のみ)。「アイデンティコン」「自動生成アイコン」「自動生成アバター」で該当する IPSJ・J-STAGE 論文は見つからなかった。
- [18] の本文(identicon-model の定義、参加者数、結果)と [20] の書誌は、www.ieice.org と cir.nii.ac.jp にアクセスして確認する必要がある。
