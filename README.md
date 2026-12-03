# rtop

Monitor de sistema e gerenciador de tarefas **100% em Rust puro** com interface nativa **GTK4 (4.12+)** e **Libadwaita (1.4+)**, adaptável aos temas claro e escuro do sistema.

---

## Recursos

- **CPU com telemetria real multi-núcleo:** leitura da frequência média entre todos os núcleos online (`cpufreq` e fallback para `/proc/cpuinfo`), frequência base real (`base_frequency` / parsing de modelo / `max_freq`), contagem de soquetes e núcleos físicos via sysfs topology, caches L1/L2/L3 deduplicados, suporte a x86_64 e ARM/RISC-V, e sensores térmicos (`hwmon` com fallback dinâmico em `/sys/class/thermal`).
- **Memória:** consumo em tempo real, composição visual (em uso, cache/buffers e disponível), swap e detecção segura sem valores fictícios.
- **Discos:** suporte a NVMe SSD, SATA/SAS, eMMC/SD, discos virtuais (`vd*`/`xvd*`), dispositivos removíveis e volumes com **LUKS + LVM** via resolução recursiva de `slaves` no `/sys/block`, além de gráficos de atividade, leitura e gravação.
- **Rede:** monitoramento de interfaces Wi-Fi, Ethernet e VPN com ordenação estável, filtragem automática de interfaces virtuais de containers (`veth`, `docker`, `br-`, `virbr`, etc.), sparkline auto-escalável e eixo Y compacto (`KB/s`, `MB/s`, `Mbps`).
- **GPUs:** suporte a **Intel** (`i915` e `xe`), **AMD** (`amdgpu`), **NVIDIA** (via `libnvidia-ml.so.1` em x86_64 e aarch64), além de drivers de VMs e placas ARM (`bochs`, `cirrus`, `simpledrm`, `vboxvideo`, `vc4`, `panfrost`, etc.).
- **Gerenciador de Processos:** separação de aplicativos e processos em segundo plano, busca instantânea, ordenação estável, detalhes do processo e envio de sinais (`SIGTERM`/`SIGKILL`).
- **Serviços Systemd:** integração nativa via D-Bus (`zbus`) com fallback para `systemctl --plain`, filtros rápidos e ações de iniciar, parar e reiniciar.
- **Interface Moderna:** `AdwHeaderBar`, seletor de abas segmentado com ícones, cartões de métricas, gráficos Cairo com efeito glow e tela de Configurações centralizada (`AdwClamp`).

---

## Requisitos do Sistema

Compatível com distribuições Linux com **GTK >= 4.12** e **Libadwaita >= 1.4** (incluindo **Ubuntu 24.04 LTS+**, **Debian 13+**, **Fedora 40+** e **Arch Linux**).

### Dependências de compilação (Debian / Ubuntu)

```bash
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libgtk-4-dev libadwaita-1-dev
```

*(Também requer o toolchain Rust/Cargo instalado, ex: via `rustup`.)*

---

## Compilação a partir do Código-Fonte

```bash
# Executar testes unitários
cargo test

# Compilar binário otimizado (LTO)
cargo build --release
```

O binário final será gerado em `target/release/rtop`.

---

## Empacotamento (`.deb` e multi-distro)

Execute o script de empacotamento para compilar em modo release e gerar os artefatos em `dist/`:

```bash
./scripts/build-packages.sh
```

Para instalar o pacote `.deb` gerado em Debian/Ubuntu:

```bash
sudo apt install ./dist/rtop_0.2.0-1_amd64.deb
```

---

## Uso via Linha de Comando

```bash
# Abrir na aba padrão (ou última aba salva)
rtop

# Abrir diretamente em uma aba específica
rtop --tab performance
rtop --tab apps
rtop --tab services
rtop --tab settings

# Exibir versão
rtop --version
```

---

## Licença

Distribuído sob a licença **GPL-3.0-or-later**. Consulte o arquivo [COPYING](COPYING) para mais detalhes.
