# Nouveautés de Vigie

Une section par version, la plus récente en haut. La section de la version publiée devient le texte de la « Release » GitHub et la fenêtre de mise à jour de Vigie l'affiche.

## 0.14.10

**Mac : la version qui manquait.** La 0.14.9 n'était sortie que pour Windows, à cause d'une erreur de fabrication. Sous Windows, rien ne change.

Sur Mac, cette version apporte donc les nouveautés de la 0.14.9 :

- **BoursoBank** : tes comptes bancaires dans Vigie, en lecture seule, avec les pages **Comptes** (solde, courbe, opérations) et **Dépenses** (total du mois comparé à tes habitudes, catégories).
- **À savoir** : cet accès n'est pas officiel, BoursoBank peut le couper à tout moment. Ton mot de passe n'est pas gardé. Tes opérations restent sur ton ordinateur, dans la base de Vigie, qui n'est pas chiffrée.

Si tu viens de la 0.14.8 ou d'avant, la base de Vigie passe à une nouvelle version à la première ouverture : une Vigie plus ancienne ne pourra plus l'ouvrir.

## 0.14.9

**BoursoBank : tes comptes bancaires dans Vigie.** Ajoute BoursoBank comme un courtier : tu te connectes, tu confirmes sur ton téléphone si la banque le demande, puis tu choisis les comptes à suivre.

- **Comptes** : ton solde, sa courbe sur trois mois au plus, et tes opérations, avec une recherche.
- **Dépenses** : le total du mois comparé à tes trois mois précédents au même jour, et le détail par catégorie. Les virements retrouvés chez tes courtiers ne comptent pas comme des dépenses. Si une catégorie ne te convient pas, clique dessus pour la changer.
- **Lecture seule** : Vigie ne fait ni virement ni paiement. Ton mot de passe n'est pas gardé. Tes opérations restent sur ton ordinateur, dans la base de Vigie, qui n'est pas chiffrée, et ne partent jamais vers l'assistant.
- **À savoir** : cet accès n'est pas officiel. BoursoBank peut le couper ou changer son site à tout moment. Les comptes joints, les livrets et les cartes à débit différé n'ont pas pu être essayés.

Ton solde bancaire n'est jamais additionné à tes placements.

À la première ouverture, la base de Vigie passe à une nouvelle version : une Vigie plus ancienne ne pourra plus l'ouvrir.

## 0.14.8

**IG : la page Marge devient un calculateur de risque.** Vigie ne fait toujours que lire : elle ne passe jamais d'ordre.

- **Maintenant** : ton coussin avant la fermeture par IG, la perte si tous tes stops sont touchés, et tes limites, que tu fixes toi-même. Aucune n'est mise d'avance.
- **Prévoir** : le mois qui vient, les jours de crise (tu peux changer leurs chiffres), un curseur pour voir l'effet d'un mouvement des marchés, et tes positions rejouées sur un an. Ce sont des estimations.
- **Atelier** : change la taille de tes positions, ou essaies-en une de plus, et compare avec ton compte actuel. La recherche d'un marché interroge IG seulement quand tu cliques.
- **À vérifier** : pour un marché que tu n'as jamais eu, compare la marge affichée avec celle du ticket d'IG.

**Linxea : tes supports se suivent comme des titres.** La page Marchés remplace la page Positions, avec la liste de tes supports, leur graphique et tes gains par période. Les cours viennent de Yahoo, en différé.

À la première ouverture, la base de Vigie passe à une nouvelle version : une Vigie plus ancienne ne pourra plus l'ouvrir.

## 0.14.7

**XTB : une action américaine n'est plus affichée « Fermé » alors que sa bourse est ouverte.**

- **La cause** : Vigie lisait parfois son cours sur une place européenne où elle s'échange peu, et qui n'avait pas de cours du jour.
- **Maintenant** : son cours vient d'abord de sa bourse américaine, converti en euros. Les titres déjà suivis changent de place tout seuls.
- **Le matin**, ces actions affichent donc « Fermé » jusqu'à l'ouverture américaine, à 15 h 30 en général.

## 0.14.6

**Linxea : un vrai suivi de ton assurance vie**, à partir du Relevé de Situation.

- **Ce qu'il faut déposer** : le « Relevé de Situation » PDF de ton espace Linxea. Il remplace l'export Excel. Il reprend tout depuis l'ouverture, donc le dernier suffit.
- **Ton gain réel** : la valeur, moins ce que tu as versé. Les frais et les supports vendus sont comptés.
- **Page Bilan** : versé, retiré et gain, la courbe depuis l'ouverture, les frais par an, les 8 ans et la part imposable d'un rachat.
- **Nouvelle page Opérations** : versements, arbitrages et frais, avec le détail par support.
- **Une opération que Vigie ne connaît pas encore** (un rachat, par exemple) fait refuser le relevé, en la nommant.

À la première ouverture, la base de Vigie passe à une nouvelle version : une Vigie plus ancienne ne pourra plus l'ouvrir.

## 0.14.5

**Nouveau : ton assurance vie Linxea dans Vigie**, à côté de tes courtiers.

- **Pour l'ajouter** : clique sur le « + » en haut, choisis Linxea, puis dépose l'export Excel de ton espace Linxea. Vigie te montre son contenu avant de l'ajouter. Aucun identifiant à donner ; ton nom et le fichier ne sont pas gardés.
- **Page Positions** : tes supports, leur cours, leur prix de revient et leur gain. Entre deux relevés, un ETF ou un fonds suit son cours quand Vigie en trouve un qui correspond au relevé. Sinon elle garde la valeur du relevé.
- **Page Bilan** : la valeur du contrat à chaque relevé, la répartition et la date des 8 ans.
- **Le gain est celui de tes supports actuels**, hors fonds en euros. Ce n'est pas le gain depuis l'ouverture : l'export ne donne ni tes versements ni tes rachats.

À la première ouverture, la base de Vigie passe à une nouvelle version : une Vigie plus ancienne ne pourra plus l'ouvrir.

## 0.14.4

**Vigie ne passe jamais d'ordre chez IG** : elle ne fait que lire.

- **IG, page Positions** : le même écran que les autres courtiers. À gauche tes positions, au milieu le graphique du marché choisi (les bougies d'IG, de 1 minute au mois, avec les indicateurs et le dessin), à droite ce que vaut chaque compte et ce qu'il a gagné cette semaine et ce mois-ci.
- **Sur le graphique** : le niveau d'ouverture de la position, son stop et sa limite.
- **IG limite l'historique des cours** : Vigie garde les bougies déjà lues et le dit quand il n'en reste plus à lire.

À la première ouverture, la base de Vigie passe à une nouvelle version : une Vigie plus ancienne ne pourra plus l'ouvrir.

## 0.14.3

- **« Fermé » quand la place ne cote pas** : le mot remplace la courbe du jour, dans la liste et en plein écran, et la variation, celle de la dernière séance, passe en gris. Elle n'est plus dite « aujourd'hui ». Chez XTB, il remplace aussi la date affichée sous la variation.
- **Point rouge sur la roue** : les réglages disent maintenant quel service n'a pas répondu, à quelle heure, et ce qui peut ne pas être à jour.
- **Trade Republic n'est plus dit en échec après une session expirée** : Vigie se reconnecte sans continuer d'afficher « reconnecte-toi ».

## 0.14.2

- **Trade Republic n'est plus dit en panne à tort** : des titres présents seulement chez XTB suffisaient à afficher « Ne répond plus » et retardaient les cours en direct au démarrage.
- **Quand une synchronisation échoue**, le bandeau et le menu de l'onglet disent pourquoi et quoi faire. « Synchroniser maintenant » reste utilisable, et l'alerte disparaît dès que tout a été relu.
- **Se reconnecter**, nouveau dans le menu de l'onglet (Trade Republic et IG) : Vigie rouvre la connexion avec tes identifiants enregistrés. Trade Republic peut te demander de confirmer sur ton téléphone.
- **Connexion qui traîne** : un bandeau le dit, et tu peux renvoyer la demande de confirmation.

## 0.14.1

- **XTB, import** : Vigie trouve beaucoup plus d'ISIN, même sans Trade Republic connecté. Les titres sont aussi cherchés chez TradingView ; seuls leur symbole et leur nom y sont envoyés.
- **XTB, recherche (Ctrl K)** : elle porte sur les actions et ETF de toutes les places, chez TradingView, et non plus sur ceux de Trade Republic. Ce que tu y tapes part vers TradingView.
- **XTB, avant l'ouverture d'une bourse** : la variation d'un titre dit la date de sa séance, au lieu d'« aujourd'hui ».

## 0.14.0

Rien ne donne de conseil, et Vigie ne passe jamais d'ordre.

- **IG**, un second courtier, par l'API officielle et en lecture seule : ton compte spread betting ou CFD, ses positions, sa marge, son levier. Le capital compte, l'exposition jamais.
- **XTB**, un troisième courtier, par l'import de son relevé Excel : mêmes pages que Trade Republic, sauf Projection et Screener. Les CFD du fichier sont laissés de côté.
- **IG, page Historique** : pour chaque compte, le résultat net, les positions ouvertes et fermées, les options à barrière (primes payées et reçues), les frais, dividendes, versements, retraits et virements, mois par mois et marché par marché. Une courbe compare la valeur de chaque compte à un indice (MSCI World, S&P 500 ou CAC 40) sans levier. Les longues listes se filtrent et se trient. Vigie lit tout l'historique qu'IG donne, et ne prend plus les frais pour des retraits.
- **Screener**, nouvel onglet (Ctrl+6) : tu dis ce qui compte pour toi (rentable, en croissance, solide, bon prix, dividende), et Vigie classe environ 2 600 sociétés d'Europe et des États-Unis, la plus proche de tes choix en premier. Cinq profils tout prêts pour commencer, un filtre par lieu de cotation et par secteur. Chaque critère affiche son ratio (marge nette, croissance du chiffre d'affaires, dette nette / EBITDA, PER, rendement), le seuil d'une bonne note et le chiffre de la société ; un clic sur une société explique chaque chiffre en clair. Les chiffres viennent de Yahoo Finance et sont relus une fois par jour, à l'ouverture de l'onglet. C'est un classement selon tes choix, pas un conseil.
- **Un onglet par courtier**, tout en haut : son nom, son gain du jour et son état. En dessous, une rangée à la couleur du courtier ouvert, avec ses pages, sa valeur et sa courbe du jour. Tu sais toujours chez qui tu es, et rien n'est additionné entre deux courtiers.
- **Chaque courtier garde sa place** : en revenant sur son onglet, tu retrouves la page et le titre que tu avais laissés.
- **Les trois points de l'onglet** : synchroniser ou importer la suite d'un fichier, déplacer l'onglet, déconnecter ou retirer le courtier. Tu peux aussi faire glisser les onglets. Le « + » en ajoute un.
- **Un courtier attend quelque chose ?** Son onglet le dit (« Code demandé », « Fichier ancien », « Déconnecté ») et un bandeau propose le bouton pour régler.
- **Un compte à levier** montre en haut son levier, sa marge utilisée et son capital.
- **Clavier** : Ctrl+Tab passe au courtier suivant, Ctrl+Maj+Tab au précédent. Ctrl+1, Ctrl+2, etc. ouvrent les pages dans l'ordre où elles sont affichées.
- Le Screener est une page de Trade Republic seulement.
- La liste des courtiers quitte les réglages : tout se fait depuis les onglets.
- **Mes gains** : sous chaque position, le nombre de titres que tu détiens.
- **Mises à jour** : une icône verte s'affiche à côté de « Vigie » quand une version attend ; un clic sur ce titre ouvre la fenêtre. Fermer la fenêtre de Vigie la quitte désormais : l'option de la zone de notification est supprimée.

À la première ouverture, la base de Vigie passe à une nouvelle version : une Vigie plus ancienne ne pourra plus l'ouvrir.

## 0.12.0

Rien ne donne de conseil. **Vigie ne passe jamais d'ordre chez IG** : elle ne fait que lire.

- **IG**, un second courtier, par l'API officielle : ton compte spread betting ou CFD (démo ou réel) se connecte depuis l'écran Connexions, avec ta clé d'API, ton identifiant et ton mot de passe, gardés dans le coffre de ton ordinateur. Pour un compte à levier, Vigie montre trois chiffres séparés : le capital (tes fonds plus tes gains en cours), l'exposition (la valeur des positions, qui n'est pas ton argent) et le levier (exposition ÷ capital), puis tes positions : sens, taille, niveau d'ouverture, cours et gain en cours. Les cours se rafraîchissent une fois par minute.
- **Le total du haut** reste général : il compte le capital de tous tes comptes, IG compris, et le gain général de la journée. Un clic sur le gain du jour ouvre le détail, avec un onglet « Tous » et un onglet par courtier.
- La fiscalité ne calcule pas encore les comptes à levier ; elle le dit.
- **Mes gains** : sous chaque position, le nombre de titres que tu détiens.
- **Mises à jour** : quand une nouvelle version attend, une icône verte s'affiche à côté de « Vigie » et du numéro de version, en haut à gauche. Un clic sur « Vigie 0.12.0 » ouvre une fenêtre pour chercher une mise à jour, lire les nouveautés et installer. L'option « garder Vigie dans la zone de notification quand je ferme la fenêtre » est supprimée : fermer la fenêtre quitte Vigie.
- **Réglages** (la roue, en haut à droite) : le thème, une case « Masquer les montants (D) » à la place de l'œil de la barre (la touche D marche toujours), puis l'état des courtiers. La liste « Dernières pannes » est retirée.

À la première ouverture, la base de Vigie passe à une nouvelle version : une Vigie plus ancienne ne pourra plus l'ouvrir.

## 0.11.0

- **Connexions**, nouvel écran : l'état de chaque connexion, la date de ses données et ce qu'elle sait faire. Vigie s'ouvre désormais même si Trade Republic n'est pas connecté : elle montre tes comptes tels qu'à la dernière synchronisation, avec les derniers cours de clôture. La recherche se limite alors aux titres déjà connus. La connexion à Trade Republic se fait depuis cet écran. Rien n'envoie quoi que ce soit à Trade Republic.

## 0.10.1

Préparation interne à plusieurs courtiers, sans changement visible.

À la première ouverture, la base de Vigie passe à une nouvelle version : une Vigie plus ancienne ne pourra plus l'ouvrir.

## 0.10.0

Rien ne donne de conseil, et rien n'envoie quoi que ce soit à Trade Republic ni à Claude.

- **Ce que tes frais coûteront**, dans « Ce que ça coûte » du Bilan : le coût des frais courants de tes ETF sur 10, 20 ou 30 ans, avec le rendement que tu choisis (0 % au départ, ou ton rendement passé, ou celui de la référence passive en un clic). Un clic sur un ETF montre les fonds connus qui suivent le même indice, triés par nom, avec tous leurs critères et ce que coûterait un changement. Tu peux en ajouter.
- **Projection**, nouvel onglet (Ctrl+6) : cinq phrases à compléter (ce que tu verses chaque mois, ce que tu retires chaque année, un rendement moyen) et la réponse en clair : ce que vaudrait ton portefeuille, ce que les retraits lui enlèvent, à partir de quelle année les gains couvrent tes retraits, ou l'année où le capital serait épuisé. Le rendement se reprend en un clic de ton passé ou du MSCI World. Graphique et tableau année par année.
- **Ma cible**, dans la Répartition du Bilan : fixe la répartition que tu veux par compte, type, secteur ou pays, et vois l'écart en points et en euros. Le simulateur affiche aussi l'écart avant et après l'opération.
- Trois tuiles à ajouter au tableau de bord : « Frais sur 30 ans », « Projection » et « Écart à ma cible ».

Ce sont des projections sur tes hypothèses, pas des prévisions. À la première ouverture, la base de Vigie passe à une nouvelle version : une Vigie plus ancienne ne pourra plus l'ouvrir.

## 0.9.0

Rien ne donne de conseil, et rien n'envoie quoi que ce soit à Trade Republic.

- **Simuler une opération** (bouton « ◇ Simuler » ou touche S) : ouvrir, renforcer, réduire ou clôturer une ligne pour voir son nouveau poids, ton prix de revient, et ce que la somme pourrait valoir dans 12 mois. Aucun ordre n'est transmis. L'analyse par Claude ne part que si tu la demandes.
- **Dans 12 mois**, dans la fiche : un mauvais cas, un cas du milieu et un bon cas, calculés sur le passé du cours et sur les objectifs des analystes, avec l'effet en euros sur ta ligne. Ce n'est pas une prévision.
- **Attentes et résultats**, dans la fiche d'une action : ce qui était attendu, ce qui a été publié, l'écart et la réaction du cours. Pour ne pas perdre les attentes au trimestre suivant, active leur conservation dans la section.
- **Le dollar, sur un an**, dans le Bilan : ce que le taux de change seul t'a fait gagner ou perdre sur tes actions américaines.
- Dans le Miroir : tes achats revendus en entier, ce qu'ont donné tes achats et ventes à 1, 3, 6 et 12 mois face à un indice, et ce qu'auraient donné les mêmes versements placés dans cet indice.
- **Depuis ta dernière visite**, une tuile à ajouter au tableau de bord du Bilan.
- Les Actualités séparent mieux les jours, les titres suivis et l'âge de chaque article.

À la première ouverture, la base de Vigie passe à une nouvelle version : une Vigie plus ancienne ne pourra plus l'ouvrir.

## 0.7.3

- Dans la répartition par pays, un ETF que Trade Republic ne détaille pas (comme le Stoxx Europe 600) reprend les pays d’un ETF physique du même indice, au lieu de rester « pays non communiqués ». La note sous le camembert le dit. Le MSCI World est géré comme avant ; le MSCI AC World est ajouté.
- Le Bilan n’affiche plus le nombre effectif de lignes, le poids des 5 premières lignes ni l’exposition par devise ; la tuile « Exposition par devise » du tableau de bord disparaît aussi. Si tu l’avais placée, sa case devient vide.
- Sur le grand graphique, l’infobulle d’une bougie s’ouvre au clic et non plus au simple survol. Un clic ailleurs, la molette ou Échap la ferment, et déplacer le graphique n’en ouvre pas.

## 0.7.2

- Quand une bourse n’a pas de cours dans l’unité choisie (certaines n’en donnent aucun en dessous du jour), le grand graphique le dit au lieu de rester vide.
- Un bouton propose alors une autre bourse qui en a. Ton choix est gardé pour ce titre, comme avec la liste « Cours affichés ».

## 0.7.1

- Le grand graphique propose maintenant 108 indicateurs : moyennes mobiles, bandes et canaux, Ichimoku, SuperTrend, SAR parabolique, points pivots, VWAP, et des mesures de force, de tendance, de volatilité et de volume.
- « Ajouter un indicateur » ouvre une liste alphabétique avec une recherche, qui reste ouverte pour en ajouter plusieurs. La période se règle en cliquant sur la pastille de l’indicateur. Tes indicateurs déjà en place sont gardés.
- Les actions et les ETF sont maintenant comptés au prix de vente, comme sur le site de Trade Republic, et non plus à mi-chemin entre prix de vente et prix d’achat. La valeur du portefeuille et les gains depuis l’achat baissent un peu, et les alertes de cours suivent ce prix. Le gain du jour en euros et la crypto ne changent pas.
- La ligne « Coût de sortie actuel » disparaît des frais et impôts : la valeur affichée en tient déjà compte.

## 0.7.0

- L’assistant répond directement : il ne commence plus par ce qu’il ne fait pas ou ce qu’il n’a pas. Il ne te dit toujours pas d’acheter ou de vendre.
- Il connaît les résultats trimestriels d’une entreprise : bénéfice, chiffre d’affaires, attentes, réaction du cours et prochaine publication.
- Il lit l’historique des cours, par jour, par semaine ou par mois.
- Il reçoit les supports et les résistances, calculés à partir des creux et des sommets de la dernière année.
- Il retrouve un titre par son nom parmi ceux que Vigie connaît, dont ta liste de suivi. Les noms de cette liste peuvent donc être envoyés à Claude quand ta question les demande.

## 0.6.0

- Le grand graphique a ses outils de dessin, dans une barre à sa gauche : lignes de tendance, rayons, lignes horizontales et verticales, flèches, retracement et extension de Fibonacci, canal parallèle, rectangle, ellipse, triangle, pinceau, texte et étiquette de prix.
- Pour mesurer : l’écart de prix (avec le %), l’écart de dates (nombre de bougies et durée), ou les deux. Les positions acheteuse et vendeuse montrent l’objectif, le stop et le ratio gain/risque.
- La petite flèche à côté d’un outil ouvre tous ceux de son groupe. L’aimant colle les points aux prix des bougies ; tu peux aussi rester en mode dessin, verrouiller, masquer ou supprimer tous les dessins.
- Clique sur un dessin pour le déplacer, le modifier par ses poignées ou changer sa couleur, son épaisseur et son trait. Suppr l’efface, Ctrl+Z revient en arrière ; Alt+T, Alt+H, Alt+V, Alt+F et Alt+R choisissent un outil.
- Les dessins sont gardés pour chaque titre et restent à leur place quand tu zoomes ou changes d’unité.
- Sur Mac, le trousseau ne redemande plus son mot de passe après chaque mise à jour.

## 0.5.1

- Sur le grand graphique, les boutons de période (1J à Max) disparaissent : chacun changeait aussi l’unité des bougies, et la « MM 200 » n’était alors plus la même moyenne. Il reste les unités, que tu es seul à changer.
- Nouvelle unité « Mois ».
- Un graphique s’ouvre sur ses 180 dernières bougies ; la molette montre le reste de l’historique. En passant en plein écran, tu gardes ce que tu regardais.

## 0.5.0

- Le Bilan et la Fiscalité ont un deuxième affichage : « Dashboard », à côté de « Page » en haut de l’écran. Pars d’un modèle ou crée tes propres dashboards, avec le nom que tu veux. Ajoute des tuiles, puis avec « Personnaliser » déplace-les, change leur taille ou retire-les.
- Modèles du Bilan : L’essentiel, Poste de contrôle, Revenus, Risque et diversification.
- Modèles de la Fiscalité : L’essentiel, Ma déclaration, Avant de vendre. « Simuler une vente » et « PFU ou barème » s’utilisent aussi dans une tuile.
- La « Page » d’avant ne change pas, et c’est elle qui s’affiche tant que tu ne choisis pas « Dashboard ».
- Sur le grand graphique, un œil sur chaque indicateur le masque sans perdre ses réglages. La croix le retire toujours.

## 0.4.2

- Quand la Bourse est fermée, comme le samedi, les actions et les ETF n’affichent plus un gain du jour qui venait seulement de l’écart entre le prix de vente et le prix d’achat. Les gains des autres périodes qui vont jusqu’à maintenant sont calculés de la même façon et peuvent changer un peu.
- Le Bilan, la Fiscalité, les Actualités, le Miroir et les fiches s’ouvrent en haut de page, et non plus là où tu avais laissé la page précédente.
- Sur Mac, tous tes codes sont réunis dans une seule entrée du trousseau. Au premier lancement, macOS redemande une dernière fois chacun des anciens, puis une seule autorisation après chaque mise à jour.

## 0.4.1

- Dans le Bilan et la Fiscalité, un sommaire mène à chaque section et montre où tu es.
- Les textes gris sont plus lisibles, en thème sombre comme en clair.
- Dans le détail du gain du jour, un cadre réunit ce qui appartient au « Pourquoi ? » que tu as ouvert.
- Dans les réglages de Claude, installer et connecter Claude Code est guidé pas à pas, avec un bouton « Copier » pour chaque commande.

## 0.4.0

- Nouvel onglet « Miroir » (Ctrl 5) : ce que tes opérations disent de ta façon d’investir (ventes en gain ou en perte, ce que le cours a fait après tes ventes, achats après une hausse, renforcements, durée de détention, rythme). Tout est calculé sur ton ordinateur ; Claude ne les commente que si tu le demandes, sans montant, nom de titre ni date.
- Dans la Fiscalité, « Pour ta déclaration » : pour une année terminée, les cases et les lignes à reporter, avec le même tableau dans l’export CSV. C’est une aide indicative, à comparer avec les documents de Trade Republic.
- La Fiscalité s’exporte aussi en PDF.
- La plus-value d’une vente de crypto avec des frais est calculée comme le demande la notice 2086 : elle peut changer un peu.

## 0.3.11

- « Comparer », sur le grand graphique : ajoute la courbe du MSCI World, le S&P 500, le CAC 40 ou n’importe quel titre trouvé par la recherche. Les deux courbes partent du même point au bord gauche, et la pastille donne la performance de chacune sur la partie affichée.
- Dans le Bilan, la répartition devient un camembert. Les secteurs et les pays sont lus titre par titre, y compris à l’intérieur des ETF, et l’or et l’argent physiques comptent en « Métaux précieux ».
- « Quels titres bougent ensemble ? » : le tableau des corrélations est expliqué, avec les paires les plus liées et les moins liées nommées en clair.

## 0.3.10

- Vigie est plus rapide pour changer de titre et ouvrir une fiche.
- Une icône reste dans la zone de notification : survole-la pour voir le gain du jour. Un réglage permet d’y garder Vigie quand tu fermes la fenêtre.
- Les résultats des entreprises et les dividendes s’affichent sur le grand graphique (bulles « E » et « D »).
- De nouvelles alertes, dans la liste « Me prévenir quand… » d’un titre, et une cloche (Ctrl K) qui les rassemble avec le journal de celles déjà déclenchées.
- « Pourquoi ? », dans le détail du gain du jour, montre ce qui s’est passé sur un titre.
- Dans le Bilan : « À venir » (agenda et dividendes attendus sur 12 mois), « Vue de l’intérieur » des ETF, « Risque » et « Ce que ça coûte ».
- Dans la Fiscalité : « Simuler une vente », « PFU ou barème », les moins-values qui expirent cette année et le compte à rebours des cinq ans du PEA, avec une notification ce jour-là.

## 0.3.9

- Trie tes positions dans « Mes gains » : clique sur Titre, Valeur ou Gain, et clique à nouveau pour inverser l'ordre.
- Dans « Mes titres », le bouton « Jour » classe chaque groupe par variation du jour : les plus fortes hausses, puis les plus fortes baisses, puis l'ordre d'origine.
- Les noms longs de la liste passent sur deux lignes au lieu d'être coupés.
- Les petites courbes de la liste et du bandeau montrent maintenant la journée en cours, depuis la clôture de la veille, en vert ou en rouge comme la variation.

## 0.3.8

- Nouvel onglet « Actualités » (Ctrl 4) : d'un côté les titres de presse qui citent les actions et les cryptos que tu détiens, de l'autre ceux des marchés (Paris, Wall Street, banques centrales, crypto). Un clic ouvre l'article dans ton navigateur.
- La fiche d'une action ou d'une crypto affiche aussi ses actualités.
- C'est à activer dans l'onglet : les articles viennent de Google Actualités, qui reçoit alors le nom des titres recherchés, sans quantité ni montant.

## 0.3.7

- Clique sur le gain du jour, en haut à droite, pour voir son détail : une ligne par titre et par compte, avec le gain en euros et en %, de la plus forte hausse à la plus forte baisse, et le total de chaque compte. Les titres vendus dans la journée et les dividendes reçus sont comptés.
- Dans ce panneau, la courbe de la journée est plus grande : passe la souris dessus pour lire l'heure et le gain à ce moment-là.
- Un clic sur une ligne ouvre le titre ; Échap ou un clic ailleurs ferme le panneau. En mode discret, les montants et la courbe sont masqués et les lignes sont classées par nom.

## 0.3.6

- Les actions et les ETF sont maintenant valorisés comme dans Trade Republic, à mi-chemin entre le prix de vente et le prix d'achat. La valeur du portefeuille, les gains et les alertes s'en rapprochent. En vendant tout de suite, tu toucherais un peu moins. La crypto ne change pas.
- La courbe du jour, en haut à droite, et son infobulle sont corrigées : elles utilisent les cours de la journée de Trade Republic, avec le même calcul que le montant affiché. Les achats et les ventes du jour comptent à partir de leur heure.

## 0.3.5

- La courbe du jour, en haut à droite, est corrigée : elle part maintenant de la clôture de la veille (le pointillé) et ne glisse plus sous le zéro. Les valeurs dont la Bourse n'a pas encore ouvert, comme les américaines le matin, restent à leur clôture jusqu'à leur ouverture, et la courbe finit sur le montant affiché.
- Passe la souris sur cette courbe : une infobulle donne l'heure et le gain du jour à ce moment-là, en vert ou en rouge.

## 0.3.4

- Le graphique d'un titre coté en dollars (ou dans une autre devise que l'euro) affiche maintenant ta ligne « Mon prix de revient (converti) ». Elle est placée à l'endroit où ta position passe de la perte au gain, au taux de change du jour.
- La liste des titres et « Mes gains » se replient avec les flèches de leur titre, ou avec les touches L et G. Dans une fenêtre étroite, « Mes gains » glisse par-dessus le graphique.
- Vigie tient mieux dans une petite fenêtre : la barre du haut ne casse plus ses chiffres sur plusieurs lignes.
- Mode discret : les flèches, les courbes, les barres et les couleurs de gain ou de perte sont aussi masquées, ainsi que les pourcentages, qui auraient laissé deviner tes montants.

## 0.3.3

- Le gain du jour, en haut à droite, est plus grand : un carré avec le montant, le pourcentage et la courbe de la journée. Le pointillé de la courbe est la clôture de la veille : sous le pointillé, la journée est en baisse ; au-dessus, elle est en hausse.
- Graphique : choisis le style des prix (bougies, bougies creuses, Heikin-Ashi, barres, ligne ou aire) et leurs couleurs.
- Graphique : deux nouveaux indicateurs, le stochastique et l'ATR, et chaque indicateur se règle (périodes, couleurs, épaisseur du trait).

- « Depuis le 1er janvier », « Sur 1 an » et « Depuis l'origine » : le pourcentage rapporte maintenant ton gain ou ta perte à l'argent que tu as investi. Il est ainsi proche de celui de Trade Republic. Les montants en euros ne changent pas.
- Le numéro de version de Vigie est affiché en haut à gauche, à côté de son nom.

## 0.3.1

- Vigie existe aussi pour Mac, avec les mêmes mises à jour automatiques que sous Windows.

## 0.3.0

- Mode discret : la touche D (ou l'œil en haut à droite) masque tes montants, pour partager ton écran sans rien dévoiler.
- Export PDF du Bilan d'une année (bouton « Exporter en PDF » dans le Bilan).
- Vigie se met à jour toute seule : elle te prévient quand une nouvelle version est prête et l'installe en un clic.
- Les crypto-monnaies sans cotation en euros sur Binance prennent leur cours sur Yahoo.
