//! Base de conhecimento agronomico embarcada do RAG local (Sprint AI-9).
//!
//! Textos tecnicos proprios da plataforma, escritos para viticultura e fruticultura de clima
//! temperado de altitude. Cada entrada: (id, titulo, cultura, etiquetas, corpo).
//! Cultura: "uva", "maca" ou "geral".

pub struct KbDoc {
    pub id: &'static str,
    pub title: &'static str,
    pub crop: &'static str,
    pub tags: &'static str,
    pub body: &'static str,
}

pub const KB_VERSION: &str = "vitifield-kb-2026.12";

pub const KB: &[KbDoc] = &[
    KbDoc {
        id: "kb-mildio-epidemiologia",
        title: "Míldio da videira: condições de infecção e regra 10-10-24",
        crop: "uva",
        tags: "mildio plasmopara doenca fungica infeccao chuva molhamento",
        body: "O míldio da videira é causado pelo oomiceto Plasmopara viticola e é a doença foliar mais destrutiva em regiões chuvosas. A infecção primária depende de água livre sobre os tecidos: os oósporos germinam no solo úmido e são lançados à folhagem pelos respingos de chuva. Uma referência prática de campo é a regra 10-10-24: temperatura média acima de 10 °C, pelo menos 10 mm de chuva e brotos com mais de 10 cm em um período de 24 a 48 horas indicam condição favorável à infecção primária. As infecções secundárias ocorrem a partir de esporângios produzidos à noite com umidade relativa acima de 95% e temperatura entre 18 e 25 °C, sendo disseminados pelo vento. O período de incubação varia de 5 a 18 dias conforme a temperatura, e o aparecimento das manchas de óleo marca o fim desse ciclo.",
    },
    KbDoc {
        id: "kb-mildio-manejo",
        title: "Míldio da videira: manejo preventivo e curativo",
        crop: "uva",
        tags: "mildio controle fungicida cobre sistemico calda bordalesa pulverizacao",
        body: "O controle do míldio deve ser preventivo e orientado por risco climático. Fungicidas protetores à base de cobre ou ditiocarbamatos precisam estar sobre a folha antes da chuva infectante; a lavagem por chuvas acima de 25 a 30 mm costuma exigir reaplicação. Produtos sistêmicos e penetrantes têm efeito curativo limitado a 2 ou 3 dias após a infecção e devem ser alternados entre grupos de modo de ação para evitar resistência. Práticas culturais reduzem a pressão da doença: desfolha na zona dos cachos, desbrota, condução que favoreça a ventilação e drenagem do solo. Os períodos mais críticos vão da brotação à pré-floração e da floração até o grão ervilha, quando inflorescências e cachos jovens são altamente suscetíveis.",
    },
    KbDoc {
        id: "kb-oidio",
        title: "Oídio da videira: clima seco, sombra e controle",
        crop: "uva",
        tags: "oidio erysiphe doenca fungica enxofre sombra umidade",
        body: "O oídio, causado por Erysiphe necator, se desenvolve com temperaturas entre 20 e 27 °C e umidade relativa moderada a alta, sem necessidade de água livre na folha. Chuva intensa e temperaturas acima de 35 °C reduzem a esporulação. Os sintomas são um pó branco-acinzentado sobre folhas, ramos e bagas; bagas atacadas cedo racham e ficam expostas à podridão. O enxofre molhável ou em pó é eficiente e de baixo custo, mas pode causar fitotoxicidade acima de 30 °C. Dosséis densos e sombreados favorecem a doença, por isso desbrota e desfolha moderada são aliadas do controle químico.",
    },
    KbDoc {
        id: "kb-botrytis",
        title: "Podridão cinzenta (Botrytis) na maturação da uva",
        crop: "uva",
        tags: "botrytis podridao cinzenta maturacao colheita chuva cacho compacto",
        body: "A podridão cinzenta, causada por Botrytis cinerea, ataca principalmente na maturação, quando o teor de açúcar sobe e a casca da baga fica mais fina. Chuvas próximas à colheita, cachos compactos, ferimentos por insetos ou rachaduras e excesso de vigor com nitrogênio elevado aumentam o risco. O manejo combina desfolha na zona dos cachos após a floração, controle do vigor, aplicações nos estádios de fim de floração, fechamento do cacho e início da maturação, e colheita antecipada quando a previsão indicar chuvas prolongadas. Respeitar o período de carência dos fungicidas é obrigatório para não deixar resíduos no vinho ou na uva de mesa.",
    },
    KbDoc {
        id: "kb-antracnose-uva",
        title: "Antracnose da videira em brotações jovens",
        crop: "uva",
        tags: "antracnose elsinoe broto jovem chuva frio primavera",
        body: "A antracnose da videira, causada por Elsinoe ampelina, é favorecida por primaveras frias e chuvosas, atacando brotos, folhas e bagas jovens com lesões escuras de centro acinzentado, conhecidas como olho de passarinho. O fungo sobrevive em ramos e gavinhas infectados da safra anterior, por isso a poda de limpeza e a retirada desse material do vinhedo são importantes. Tratamentos de inverno com produtos à base de cobre ou cal sulfurada reduzem o inóculo, e as aplicações no início da brotação protegem o tecido novo enquanto ele é mais suscetível.",
    },
    KbDoc {
        id: "kb-sarna-mills",
        title: "Sarna da macieira: tabela de Mills e infecção primária",
        crop: "maca",
        tags: "sarna venturia macieira mills molhamento temperatura infeccao ascosporo",
        body: "A sarna da macieira, causada por Venturia inaequalis, é a principal doença da cultura em regiões úmidas. Os ascósporos amadurecem nas folhas caídas no inverno e são liberados com a chuva a partir da brotação. A infecção depende da combinação entre horas de molhamento foliar contínuo e temperatura média, relação descrita pela tabela de Mills: em torno de 6 °C são necessárias cerca de 25 horas de molhamento para infecção leve, enquanto entre 17 e 24 °C bastam aproximadamente 9 horas. O período de maior risco vai do ponta verde até o fim da queda das pétalas, quando o inóculo primário está no máximo e os tecidos são muito suscetíveis.",
    },
    KbDoc {
        id: "kb-sarna-manejo",
        title: "Sarna da macieira: estratégia de controle",
        crop: "maca",
        tags: "sarna controle fungicida preventivo curativo folhas caidas ureia",
        body: "A estratégia contra a sarna combina redução de inóculo e proteção no período de ascósporos. No outono, a aplicação de ureia a 5% nas folhas antes da queda e a trituração das folhas no chão aceleram a decomposição e reduzem a carga de ascósporos da primavera seguinte. Na safra, fungicidas protetores devem cobrir os tecidos antes de cada chuva prevista, e produtos com ação curativa podem ser usados até 48 a 72 horas após o início do molhamento, conforme o grupo químico. Monitorar molhamento e temperatura com estações próprias permite aplicar apenas quando a tabela de Mills indicar infecção, reduzindo o número de tratamentos.",
    },
    KbDoc {
        id: "kb-mancha-gala",
        title: "Mancha foliar da Gala e podridão amarga",
        crop: "maca",
        tags: "mancha foliar gala glomerella colletotrichum podridao amarga verao calor chuva",
        body: "A mancha foliar da Gala, associada a espécies de Colletotrichum, causa desfolha severa no verão em cultivares sensíveis como Gala e suas mutações. Ocorre com temperaturas acima de 20 °C e chuvas frequentes, e a desfolha precoce reduz as reservas da planta e o florescimento da safra seguinte. A podridão amarga, também causada por Colletotrichum, atinge os frutos próximos à colheita com lesões circulares deprimidas. O controle exige proteção contínua no verão com fungicidas de contato e sistêmicos alternados, especialmente após chuvas, além de remoção de frutos mumificados que servem de fonte de inóculo.",
    },
    KbDoc {
        id: "kb-horas-frio",
        title: "Horas de frio, dormência e cultivares de macieira",
        crop: "maca",
        tags: "horas de frio dormencia chilling brotacao gala fuji exigencia",
        body: "Fruteiras de clima temperado precisam acumular frio no inverno para superar a endodormência. O método clássico conta as horas com temperatura igual ou inferior a 7,2 °C; modelos mais completos, como o de unidades de frio, também descontam horas muito quentes que revertem parte do acúmulo. Cultivares de macieira de alta exigência, como Fuji, precisam de 700 a 800 horas ou mais, enquanto Gala costuma exigir algo entre 500 e 600 horas. Frio insuficiente provoca brotação e floração irregulares e prolongadas, com flores de vários estádios no mesmo ramo, o que dificulta o raleio e o controle de doenças.",
    },
    KbDoc {
        id: "kb-quebra-dormencia",
        title: "Indução de brotação após inverno ameno",
        crop: "geral",
        tags: "quebra de dormencia cianamida oleo mineral inverno ameno brotacao uniformidade",
        body: "Em invernos com frio insuficiente, a indução química da brotação melhora a uniformidade de macieiras e videiras. A cianamida hidrogenada, associada ou não a óleo mineral, é a ferramenta mais usada, aplicada algumas semanas antes da brotação natural esperada. A dose deve ser ajustada ao frio já acumulado: quanto menor o acúmulo, maior a necessidade, sempre respeitando o limite de fitotoxicidade e as condições de aplicação. A cianamida é tóxica para o aplicador e exige equipamento de proteção completo e abstinência de bebidas alcoólicas antes e depois do uso. Gemas já inchadas são sensíveis e podem ser queimadas por aplicações tardias.",
    },
    KbDoc {
        id: "kb-geada",
        title: "Geada tardia: temperaturas críticas e proteção",
        crop: "geral",
        tags: "geada tardia temperatura critica floracao brotacao protecao aspersao",
        body: "As geadas tardias de primavera são o maior risco climático para pomares e vinhedos de altitude. A sensibilidade aumenta com o avanço fenológico: gemas dormentes suportam vários graus negativos, mas flores abertas e frutos recém-formados podem sofrer dano a partir de aproximadamente −2 °C, e brotos verdes da videira podem ser danificados por volta de −1 °C. Geadas de radiação ocorrem em noites calmas e de céu limpo, quando o ar frio se acumula nas partes baixas do terreno. As medidas de proteção incluem escolha de áreas com boa drenagem de ar frio, aspersão sobre copa iniciada antes do ponto de congelamento e mantida até o degelo, ventiladores de inversão térmica e manutenção do solo úmido e sem cobertura alta para armazenar e liberar calor à noite.",
    },
    KbDoc {
        id: "kb-granizo",
        title: "Granizo e uso de tela antigranizo",
        crop: "geral",
        tags: "granizo tela antigranizo protecao fruto dano",
        body: "O granizo causa ferimentos que depreciam a fruta e abrem porta para podridões. Em regiões de altitude com tempestades de verão frequentes, a tela antigranizo é o único método realmente eficaz de proteção. A tela reduz levemente a radiação e pode diminuir a coloração vermelha da maçã em cultivares sensíveis, o que exige manejo de poda e de cobertura refletiva no solo para compensar. Após uma chuva de granizo sem proteção, recomenda-se aplicação de fungicida para proteger os ferimentos e avaliação de dano para ajustar a estimativa de safra e o seguro agrícola.",
    },
    KbDoc {
        id: "kb-graus-dia",
        title: "Graus-dia (GDD) e previsão de fenologia",
        crop: "geral",
        tags: "graus dia gdd soma termica fenologia maturacao temperatura base",
        body: "Os graus-dia medem o calor útil para o desenvolvimento da planta e são calculados somando, a cada dia, a diferença entre a temperatura média e a temperatura base, ignorando valores negativos. Para a videira a temperatura base usual é 10 °C. A soma térmica permite prever estádios fenológicos com mais precisão que o calendário: brotação, floração, mudança de cor das bagas e maturação ocorrem após acúmulos relativamente estáveis para cada cultivar. Comparar o acúmulo da safra com a média histórica ajuda a antecipar colheitas, programar mão de obra e ajustar as janelas de pulverização.",
    },
    KbDoc {
        id: "kb-deficit-hidrico",
        title: "Déficit hídrico, VPD e irrigação",
        crop: "geral",
        tags: "deficit hidrico vpd deficit de pressao de vapor irrigacao umidade do solo estresse",
        body: "O déficit de pressão de vapor (VPD) indica a demanda evaporativa do ar e aumenta com temperatura alta e umidade relativa baixa. Valores acima de 1,5 a 2 kPa com solo seco levam ao fechamento estomático, redução da fotossíntese e, se prolongados, a perda de calibre dos frutos. A umidade do solo deve ser acompanhada por sensores na zona radicular; quedas abaixo do limite de água facilmente disponível do solo indicam necessidade de irrigação. Na videira para vinho, um déficit moderado após a mudança de cor pode concentrar compostos de qualidade, mas déficit severo na floração e no crescimento inicial das bagas reduz a produção de forma irreversível.",
    },
    KbDoc {
        id: "kb-ndvi-ndre",
        title: "Interpretação de NDVI e NDRE no vinhedo e no pomar",
        crop: "geral",
        tags: "ndvi ndre sensoriamento remoto vigor clorofila nitrogenio satelite drone",
        body: "O NDVI relaciona as reflectâncias do infravermelho próximo e do vermelho e responde principalmente à quantidade de biomassa e cobertura verde. Em dosséis densos ele satura e perde sensibilidade. O NDRE usa a banda da borda do vermelho e é mais sensível ao teor de clorofila e ao estado nutricional, especialmente de nitrogênio, em dosséis já fechados. Mapas de vigor permitem delimitar zonas de manejo para poda, adubação, desfolha e colheita seletiva. Quedas bruscas de NDVI entre imagens próximas podem indicar estresse hídrico, desfolha por doença, granizo ou erro de nuvem, e devem ser verificadas em campo.",
    },
    KbDoc {
        id: "kb-raleio-uva",
        title: "Raleio de cachos e equilíbrio produtivo na videira",
        crop: "uva",
        tags: "raleio de cachos equilibrio vigor producao qualidade indice de ravaz",
        body: "O raleio de cachos ajusta a carga da planta ao seu potencial de amadurecer a fruta. É feito geralmente entre o grão ervilha e o início da mudança de cor, retirando cachos mal posicionados, atrasados ou excessivos. Uma referência de equilíbrio é o índice de Ravaz, razão entre a massa de uva produzida e a massa da poda de inverno: valores entre 5 e 10 costumam indicar equilíbrio para uvas de vinho. Plantas sobrecarregadas atrasam a maturação, acumulam menos açúcar e ficam mais suscetíveis a podridões, enquanto plantas com pouca carga ficam vigorosas demais e sombreadas.",
    },
    KbDoc {
        id: "kb-desfolha",
        title: "Desfolha na zona dos cachos",
        crop: "uva",
        tags: "desfolha zona dos cachos ventilacao podridao queimadura sol",
        body: "A desfolha na zona dos cachos retira as folhas basais do ramo para melhorar ventilação, penetração de calda e exposição dos cachos. Feita logo após a floração, reduz podridão cinzenta e aumenta a espessura da casca. Em regiões de sol intenso, a exposição total da face oeste pode causar queimadura das bagas, por isso a desfolha costuma ser mais intensa na face leste ou sul conforme a orientação das fileiras. A retirada excessiva de área foliar reduz a fotossíntese e pode atrasar a maturação.",
    },
    KbDoc {
        id: "kb-maturacao-uva",
        title: "Maturação da uva: açúcar, acidez e ponto de colheita",
        crop: "uva",
        tags: "maturacao brix acidez ph ponto de colheita amostragem",
        body: "O ponto de colheita da uva é definido acompanhando semanalmente o teor de sólidos solúveis (°Brix), a acidez titulável e o pH do mosto em amostras representativas de bagas de várias plantas e posições do cacho. Para espumantes colhe-se com acidez mais alta e açúcar moderado; para vinhos tintos de guarda busca-se também maturação fenólica das cascas e sementes. A estabilização do °Brix por duas leituras seguidas, a degustação das bagas e a previsão do tempo completam a decisão. Chuvas fortes na maturação diluem açúcares e elevam o risco de podridões.",
    },
    KbDoc {
        id: "kb-colheita-maca",
        title: "Ponto de colheita da maçã: amido, firmeza e açúcar",
        crop: "maca",
        tags: "colheita maca amido iodo firmeza brix armazenamento",
        body: "A colheita da maçã é decidida por índices de maturação medidos em amostras de frutos: o teste de iodo mostra a degradação do amido em escala visual, o penetrômetro mede a firmeza da polpa e o refratômetro mede os sólidos solúveis. Frutos para armazenamento prolongado em atmosfera controlada devem ser colhidos mais firmes e com menor degradação de amido do que os destinados ao consumo imediato. Na Gala, a colheita costuma ser escalonada em várias passadas, priorizando frutos com melhor cor de fundo e coloração vermelha.",
    },
    KbDoc {
        id: "kb-carencia",
        title: "Período de carência e segurança alimentar",
        crop: "geral",
        tags: "periodo de carencia residuo agrotoxico colheita seguranca caderno de campo",
        body: "O período de carência é o intervalo mínimo, em dias, entre a última aplicação de um produto fitossanitário e a colheita. Ele consta no rótulo e na bula e varia por produto e cultura. Colher antes do fim da carência pode deixar resíduos acima do limite máximo permitido, com risco à saúde e de rejeição comercial. O caderno de campo deve registrar data, produto, dose, área e responsável de cada aplicação para que a liberação de colheita de cada talhão seja calculada automaticamente.",
    },
    KbDoc {
        id: "kb-deriva",
        title: "Tecnologia de aplicação e redução de deriva",
        crop: "geral",
        tags: "deriva pulverizacao vento delta t gotas bico temperatura umidade janela",
        body: "A deriva é o deslocamento da calda para fora do alvo e aumenta com vento forte, gotas finas e ar quente e seco. Uma boa janela de pulverização tem vento entre 3 e 10 km/h, temperatura abaixo de cerca de 30 °C e umidade relativa acima de 55%. O índice Delta T, diferença entre as temperaturas de bulbo seco e de bulbo úmido, resume o risco de evaporação: valores entre 2 e 8 °C são considerados adequados. Bicos com indução de ar, ajuste do volume ao tamanho do dossel e o desligamento dos bicos voltados para fora na última fileira reduzem perdas e contaminação de áreas vizinhas. Ar totalmente parado também é arriscado, pois favorece inversão térmica e deriva de longa distância.",
    },
    KbDoc {
        id: "kb-cobre",
        title: "Uso de cobre e acúmulo no solo",
        crop: "geral",
        tags: "cobre calda bordalesa acumulo solo fitotoxicidade organico",
        body: "Os fungicidas cúpricos, como a calda bordalesa, são base do controle de míldio e de bacterioses, inclusive na produção orgânica. O cobre não se degrada e se acumula na camada superficial do solo ao longo dos anos, podendo prejudicar a microbiota, plantas de cobertura e mudas em replantio. Boas práticas incluem usar a menor dose eficaz, preferir formulações de menor teor metálico, monitorar o cobre no solo e corrigir a acidez, pois em solos ácidos o cobre fica mais disponível e tóxico. Aplicações com tempo frio e úmido podem causar fitotoxicidade em folhas jovens e frutos.",
    },
    KbDoc {
        id: "kb-calcio-bitter-pit",
        title: "Cálcio e bitter pit na maçã",
        crop: "maca",
        tags: "calcio bitter pit nutricao maca armazenamento potassio",
        body: "O bitter pit é um distúrbio fisiológico da maçã ligado à deficiência de cálcio no fruto, que se manifesta como manchas escuras e deprimidas na polpa sob a casca, muitas vezes só no armazenamento. Plantas vigorosas, com frutos grandes, baixa carga e excesso de potássio ou nitrogênio são mais propensas. Pulverizações foliares de cálcio a partir do início do crescimento dos frutos, repetidas ao longo do verão, e o equilíbrio da adubação reduzem o problema. A análise de frutos antes da colheita ajuda a prever o risco e a decidir o destino da fruta.",
    },
    KbDoc {
        id: "kb-adubacao-nitrogenio",
        title: "Adubação nitrogenada e vigor",
        crop: "geral",
        tags: "nitrogenio adubacao vigor analise foliar solo",
        body: "O nitrogênio controla o vigor vegetativo. Em excesso aumenta a densidade do dossel, o sombreamento, a suscetibilidade a doenças e reduz a coloração e a conservação dos frutos. A recomendação deve partir da análise de solo, da análise foliar no período indicado para cada cultura e do histórico de vigor e produção. Parcelar a adubação, aplicando a maior parte entre a brotação e a frutificação, melhora o aproveitamento. Mapas de NDRE ajudam a identificar zonas com deficiência ou excesso para aplicar doses variáveis.",
    },
    KbDoc {
        id: "kb-calagem",
        title: "Acidez do solo e calagem em pomares e vinhedos",
        crop: "geral",
        tags: "calagem ph acidez solo calcario aluminio implantacao",
        body: "Solos de altitude costumam ser ácidos e ricos em alumínio tóxico, o que limita o crescimento radicular. A correção deve ser feita antes da implantação, incorporando calcário em profundidade com base na análise de solo, pois depois de plantado o pomar a incorporação fica restrita. Em áreas já formadas, aplicações superficiais periódicas mantêm o pH na faixa adequada, em geral próxima de 6,0 em água para macieira e videira. O calcário dolomítico também fornece magnésio.",
    },
    KbDoc {
        id: "kb-poda-videira",
        title: "Poda de inverno da videira",
        crop: "uva",
        tags: "poda inverno videira gemas esporao vara carga",
        body: "A poda de inverno define o número de gemas e, portanto, o potencial produtivo da safra. Em cordão esporonado deixam-se esporões de duas gemas; em sistemas de poda longa deixam-se varas com mais gemas, indicadas para cultivares de baixa fertilidade das gemas basais. A carga deve considerar o vigor medido pela massa de poda do ano anterior. Podar tarde, perto da brotação, pode atrasar a brotação e reduzir o risco de geada tardia. Ferramentas devem ser desinfetadas e cortes grandes protegidos para reduzir doenças do lenho.",
    },
    KbDoc {
        id: "kb-sistemas-conducao",
        title: "Sistemas de condução: espaldeira, lira e Y",
        crop: "uva",
        tags: "sistema de conducao espaldeira lira y latada dossel",
        body: "A espaldeira mantém o dossel vertical em um plano, facilita a mecanização e favorece a qualidade em uvas para vinho, mas tem área foliar limitada por metro. A lira divide o dossel em duas cortinas inclinadas, aumentando a área foliar exposta e a produção sem perder qualidade, com custo de implantação maior. O sistema em Y tem lógica semelhante e é comum em uvas de mesa e em áreas com cobertura plástica. A escolha depende do vigor do solo, do destino da produção, da disponibilidade de mão de obra e do risco de doenças.",
    },
    KbDoc {
        id: "kb-porta-enxertos",
        title: "Porta-enxertos de macieira e densidade de plantio",
        crop: "maca",
        tags: "porta enxerto m9 marubakaido densidade plantio vigor",
        body: "Porta-enxertos ananicantes como M.9 permitem pomares de alta densidade, com entrada em produção precoce e frutos de melhor coloração, mas exigem sistema de apoio, irrigação e solos bem preparados. Porta-enxertos vigorosos, como o Marubakaido, toleram solos mais pobres e replantio, mas geram plantas grandes e de manejo mais caro; o uso de filtro de M.9 sobre Marubakaido combina rusticidade e controle de vigor. A densidade deve equilibrar vigor da combinação copa e porta-enxerto, fertilidade do solo e mecanização.",
    },
    KbDoc {
        id: "kb-mosca-frutas",
        title: "Mosca-das-frutas em macieira e videira",
        crop: "geral",
        tags: "mosca das frutas anastrepha praga monitoramento armadilha isca",
        body: "A mosca-das-frutas sul-americana causa perfurações e larvas na polpa da maçã e pode atacar uvas de mesa. O monitoramento é feito com armadilhas tipo McPhail com atrativo alimentar, verificadas semanalmente; o nível de controle usual é próximo de 0,5 mosca por armadilha por dia. O controle combina iscas tóxicas aplicadas em faixas nas bordas do pomar, onde a praga entra a partir de matas vizinhas, e inseticidas em cobertura quando o nível é ultrapassado, sempre observando o período de carência perto da colheita.",
    },
    KbDoc {
        id: "kb-grafolita",
        title: "Grafolita e confusão sexual",
        crop: "maca",
        tags: "grafolita mariposa praga feromonio confusao sexual monitoramento",
        body: "A grafolita é uma mariposa cujas larvas broqueiam ponteiros e frutos de macieira e pessegueiro. O monitoramento usa armadilhas com feromônio sexual, e a soma térmica ajuda a prever a eclosão das larvas de cada geração. A confusão sexual, com difusores de feromônio distribuídos no pomar, impede que machos encontrem as fêmeas e reduz o uso de inseticidas; funciona melhor em áreas grandes e contínuas, com reforço nas bordas.",
    },
    KbDoc {
        id: "kb-sensores-iot",
        title: "Qualidade de dados de estações meteorológicas próprias",
        crop: "geral",
        tags: "sensor estacao iot calibracao deriva congelado manutencao anomalia",
        body: "Modelos de risco de doença dependem da qualidade dos sensores de temperatura, umidade, molhamento e umidade do solo. Falhas comuns incluem sensor travado repetindo o mesmo valor, deriva lenta por envelhecimento ou sujeira, picos causados por interferência elétrica e lacunas de transmissão por bateria fraca ou sinal ruim. Recomenda-se comparar periodicamente cada estação com as vizinhas e com um termo-higrômetro de referência, limpar o abrigo e o sensor de molhamento, verificar baterias antes da primavera e descartar dos modelos as leituras marcadas como anômalas até a manutenção.",
    },
    KbDoc {
        id: "kb-cobertura-solo",
        title: "Cobertura do solo nas entrelinhas",
        crop: "geral",
        tags: "cobertura do solo entrelinha erosao materia organica competicao",
        body: "Manter cobertura vegetal nas entrelinhas protege o solo da erosão, aumenta a matéria orgânica e melhora a infiltração de água e o tráfego de máquinas após chuvas. Em períodos secos ou na floração, a cobertura compete por água e nutrientes e deve ser roçada baixa. Nas noites com risco de geada, a vegetação alta isola o solo e reduz a liberação de calor, por isso recomenda-se mantê-la roçada durante a primavera em áreas sujeitas a geadas.",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kb_is_consistent() {
        assert!(KB.len() >= 30);
        let mut ids: Vec<&str> = KB.iter().map(|d| d.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), KB.len(), "ids duplicados");
        for d in KB {
            assert!(["uva", "maca", "geral"].contains(&d.crop), "{}", d.id);
            assert!(d.body.split_whitespace().count() >= 50, "{} curto", d.id);
        }
    }
}
