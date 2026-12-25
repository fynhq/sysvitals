<p align="center">
  <img src="../logo/sysvitals_logo_1024.png" alt="SysVitals logo" width="160" />
</p>

# SysVitals

SysVitals é um monitor leve de CPU / memória / rede para a barra de tarefas do Windows e a barra de menus do macOS. Ele exibe percentuais e velocidades de transferência em tempo real, acompanha a fonte, o DPI e a aparência clara/escura do sistema e abre um gráfico de histórico de CPU / memória ao clicar.

A barra de status usa código nativo leve e permanece pequena: cerca de 10 MB no Windows 11, build release com as configurações padrão. Funciona no Windows 10 2004+ / 11 (x64, arm64) e no macOS 14+ (Apple Silicon, Intel).

[English](../README.md) | [中文](README.zh.md) | [Русский](README.ru.md) | [Español](README.es.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Français](README.fr.md) | Português | [Deutsch](README.de.md) | [العربية](README.ar.md)

## Instalação

**Windows** — baixe `SysVitals_Windows_<arch>_v<version>_setup.exe` em [Releases](https://github.com/fynhq/sysvitals/releases) e execute. O instalador instala por usuário em `%LOCALAPPDATA%\Programs\SysVitals` e não exige direitos de administrador. O portátil `..._portable.zip` extrai para uma única pasta `SysVitals/` com dois executáveis; execute `SysVitals.exe` e mantenha os dois arquivos juntos. O build não é assinado: se o SmartScreen aparecer, escolha **Mais informações → Executar assim mesmo**.

**macOS** — baixe o dmg, arraste `SysVitals.app` para `/Applications` (ou `~/Applications`) e abra o app, não os binários dentro de `Contents/MacOS`. O build tem apenas assinatura ad-hoc, sem notarização; se o macOS bloquear, remova o atributo de quarentena:

```sh
xattr -d -r com.apple.quarantine /Applications/SysVitals.app
```

Use o caminho real se instalado em `~/Applications`; adicione `sudo` em erros de permissão. O SysVitals fica na barra de menus sem ícone no Dock (a janela de ajustes pode mostrar um enquanto estiver aberta).

**Atualização e desinstalação** — ajustes, histórico e logs ficam em `%APPDATA%\SysVitals` (Windows) e `~/Library/Application Support/SysVitals` (macOS) e são mantidos entre atualizações. Não há atualização automática: execute o novo setup do Windows por cima da instalação existente (ou substitua a pasta portátil), ou substitua o app do macOS e execute o comando de quarentena novamente. Para desinstalar, use Configurações → Aplicativos no Windows (ou exclua a pasta portátil) e mova o app para o Lixo no macOS; exclua também a pasta de dados para apagar ajustes, histórico e logs. No macOS, desative primeiro Abrir ao Fazer Login.

## Uso

- Clique no indicador para abrir o gráfico de histórico de CPU / memória; clique de novo, clique fora ou pressione Esc para fechar. A janela de configurações e o gráfico também fecham com Ctrl+W / Ctrl+Q no Windows e Cmd+W / Cmd+Q no macOS.
- Clique com o botão direito para Gerenciador de Tarefas (Windows) ou Monitor de Atividade (macOS), Configurações, Reiniciar e Sair.
- As configurações são salvas imediatamente. O idioma da interface segue o sistema no primeiro início (com inglês como fallback) e pode ser alterado nas Configurações. Defina o intervalo de amostragem (1/2/3 s; padrão 2 s), o layout, os prefixos, o tema do indicador e a âncora/margem da barra de tarefas do Windows; barras de tarefas verticais são suportadas.
- Configurações e histórico seguem a aparência e a cor de destaque do sistema; o tema do indicador no Windows pode ser automático, claro ou escuro.
- Abrir ao fazer login fica desativado por padrão; no macOS, a primeira ativação pode exigir aprovação em **Ajustes do Sistema → Geral → Itens de Início e Extensões**.
- Os intervalos do histórico são 5 minutos, 1 hora, 1 dia e 1 mês; os dados são retidos por até um mês e logs com mais de 7 dias são removidos. O botão de copiar — ou Ctrl+C no Windows / Cmd+C no macOS — exporta o intervalo visível como TSV com BOM UTF-8; as taxas de rede são apenas em tempo real. A retenção do histórico é uma configuração avançada do `config.toml` (`history.retention_days`), não um controle da janela de configurações.
- No Windows, cada barra de tarefas visível tem seu próprio indicador; ative "Mostrar a barra de tarefas em todas as telas" para exibi-lo nas telas secundárias.
- Todos os dados ficam locais; não há telemetria, serviço em nuvem nem conta.

## Compilar do código-fonte

Requer uma toolchain estável do Rust (MSVC no Windows, ferramentas de linha de comando do Xcode no macOS). `cargo build` e `cargo test` cobrem o núcleo multiplataforma:

```sh
cargo build
cargo test
cargo run -p sysvitals-core --example monitor
```

Os pacotes oficiais são compilados pela CI. Para compilar um crate de plataforma no SO nativo:

```sh
cargo build -p app-win
cargo build -p app-mac
cargo build -p app-panel
```

## Licença

Distribuído sob a licença MIT. Veja [LICENSE](../LICENSE).
