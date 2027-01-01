.PHONY: check test dev bench-smoke

check:
	cargo fmt --all -- --check
	cargo clippy --locked --workspace --all-targets -- -D warnings
	cargo test --locked --workspace
	cargo deny --locked check

test:
	cargo test --locked --workspace

dev:
	cargo run --bin calcli

bench-smoke:
	cargo build --release --locked --bin calcli
	@bin="$${CARGO_TARGET_DIR:-target}/release/calcli"; \
	saida="$$("$$bin" --eval "0.1 + 0.2")"; \
	if [ "$$saida" != "0.3" ]; then \
		echo "ERRO: esperado '0.3', recebido '$$saida'" >&2; \
		exit 1; \
	fi; \
	tmp_json="$$(mktemp)"; \
	trap 'rm -f "$$tmp_json"' EXIT; \
	CALCLI_BIN="$$bin" hyperfine --shell=sh --warmup 3 --runs 20 --export-json "$$tmp_json" '"$$CALCLI_BIN" --eval "0.1 + 0.2"' || exit 1; \
	amostras="$$(LC_ALL=C awk 'encerrado { next } /"results":/ { em_resultados = 1; next } em_resultados && /"measurements":/ { em_medicoes = 1; next } em_resultados && em_medicoes && /"summary":/ { em_medicoes = 0; encerrado = 1; next } em_resultados && em_medicoes && /"time_wall_clock":/ { em_valor = 1; next } em_resultados && em_medicoes && em_valor && /"value":/ { linha = $$0; sub(/^[^:]*:[ \t]*/, "", linha); sub(/[, \t].*$$/, "", linha); print linha; em_valor = 0 }' "$$tmp_json")"; \
	total="$$(printf '%s\n' "$$amostras" | LC_ALL=C awk 'NF { n++ } END { print n + 0 }')"; \
	if [ "$$total" -eq 0 ]; then \
		echo "ERRO: não foi possível extrair amostras do JSON do hyperfine" >&2; \
		exit 1; \
	fi; \
	posicao="$$(LC_ALL=C awk -v n="$$total" 'BEGIN { print int((95 * n + 99) / 100) }')"; \
	p95_ms="$$(printf '%s\n' "$$amostras" | LC_ALL=C sort -g | LC_ALL=C awk -v p="$$posicao" 'NF { n++; if (n == p) { printf "%.3f", $$1 * 1000; exit } }')"; \
	if [ -z "$$p95_ms" ]; then \
		echo "ERRO: não foi possível calcular o p95 das amostras do hyperfine" >&2; \
		exit 1; \
	fi; \
	echo "p95 cold start: $${p95_ms} ms (teto ADR-0001: 50.000 ms)"; \
	LC_ALL=C awk -v m="$$p95_ms" 'BEGIN { exit (m > 50.0 ? 1 : 0) }'
