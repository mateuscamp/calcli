.PHONY: check test dev bench-smoke

check:
	cargo fmt --all -- --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test --workspace
	cargo deny check

test:
	cargo test --workspace

dev:
	cargo run --bin calcli

bench-smoke:
	cargo build --release --bin calcli
	@saida="$$(./target/release/calcli --eval "0.1 + 0.2")"; \
	if [ "$$saida" != "0.3" ]; then \
		echo "ERRO: esperado '0.3', recebido '$$saida'" >&2; \
		exit 1; \
	fi
	@tmp_json="$$(mktemp)"; \
	trap 'rm -f "$$tmp_json"' EXIT; \
	hyperfine --warmup 3 --runs 20 --export-json "$$tmp_json" './target/release/calcli --eval "0.1 + 0.2"'; \
	mediana_ms="$$(LC_ALL=C awk -F: '/"summary":/ { em_resumo=1 } em_resumo && /"time_wall_clock":/ { em_wall=1 } em_wall && /"median":/ { gsub(/[, ]/, "", $$2); printf "%.3f", $$2 * 1000; exit }' "$$tmp_json")"; \
	if [ -z "$$mediana_ms" ]; then \
		echo "ERRO: não foi possível extrair summary.time_wall_clock.median do JSON do hyperfine" >&2; \
		exit 1; \
	fi; \
	echo "Mediana cold start: $${mediana_ms} ms (teto ADR-0001: 50.000 ms)"; \
	LC_ALL=C awk -v m="$$mediana_ms" 'BEGIN { exit (m > 50.0 ? 1 : 0) }'
