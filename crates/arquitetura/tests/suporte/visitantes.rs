use proc_macro2::{Delimiter, Ident, Spacing, Span, TokenStream, TokenTree};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{
    Attribute, ImplItemFn, ItemConst, ItemEnum, ItemExternCrate, ItemFn, ItemImpl, ItemMod,
    ItemStatic, ItemStruct, ItemTrait, ItemType, ItemUse, Meta, Path, Token, TraitItemFn, UseTree,
    Visibility,
};

#[derive(Debug, Clone)]
pub struct SimboloPublico {
    pub nome: String,
    pub linha: usize,
}

#[derive(Debug, Clone)]
pub struct FuncaoEncontrada {
    pub nome: String,
    pub linha_inicio: usize,
    pub total_linhas: usize,
}

#[derive(Debug, Clone)]
pub struct ReferenciaModulo {
    pub caminho: Vec<String>,
    pub linha: usize,
}

#[derive(Default)]
pub struct ColetorAst {
    pub simbolos_publicos: Vec<SimboloPublico>,
    pub funcoes: Vec<FuncaoEncontrada>,
    pub referencias: Vec<ReferenciaModulo>,
    pub linhas_allow: Vec<usize>,
    pub macros_inclusao: Vec<(String, usize)>,
}

impl ColetorAst {
    pub fn coletar(arquivo: &syn::File) -> Self {
        let mut coletor = Self::default();
        coletor.visit_file(arquivo);
        coletor
    }

    fn registrar_attribute(&mut self, attr: &Attribute) {
        let linha = attr.span().start().line;
        let ultimo = attr
            .path()
            .segments
            .last()
            .map(|segmento| segmento.ident.to_string());
        match ultimo.as_deref() {
            Some("allow" | "expect") => self.linhas_allow.push(linha),
            Some("cfg_attr") => self.registrar_cfg_attr(attr, linha),
            _ => {}
        }
    }

    fn registrar_cfg_attr(&mut self, attr: &Attribute, linha: usize) {
        let Ok(lista) = attr.meta.require_list() else {
            return;
        };
        let Ok(metas) = lista.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
        else {
            if tokens_contem_allow_ou_expect(lista.tokens.clone()) {
                self.linhas_allow.push(linha);
            }
            return;
        };
        for meta in metas {
            self.registrar_meta_cfg(&meta, linha);
        }
    }

    fn registrar_meta_cfg(&mut self, meta: &Meta, linha: usize) {
        let ultimo = meta
            .path()
            .segments
            .last()
            .map(|segmento| segmento.ident.to_string());
        if matches!(ultimo.as_deref(), Some("allow" | "expect")) {
            self.linhas_allow.push(linha);
            return;
        }
        if ultimo.as_deref() != Some("cfg_attr") {
            return;
        }
        let Meta::List(lista) = meta else {
            return;
        };
        let Ok(filhos) = lista.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
        else {
            if tokens_contem_allow_ou_expect(lista.tokens.clone()) {
                self.linhas_allow.push(linha);
            }
            return;
        };
        for filho in filhos {
            self.registrar_meta_cfg(&filho, linha);
        }
    }

    fn registrar_fn(&mut self, nome: String, span: Span) {
        let inicio = span.start().line;
        let fim = span.end().line;
        self.funcoes.push(FuncaoEncontrada {
            nome,
            linha_inicio: inicio,
            total_linhas: fim.saturating_sub(inicio) + 1,
        });
    }

    fn registrar_publico(&mut self, vis: &Visibility, nome: String, span: Span) {
        if matches!(vis, Visibility::Public(_)) {
            self.simbolos_publicos.push(SimboloPublico {
                nome,
                linha: span.start().line,
            });
        }
    }

    fn coletar_use_tree(&mut self, prefixo: &mut Vec<String>, tree: &UseTree, linha: usize) {
        match tree {
            UseTree::Path(p) => {
                prefixo.push(p.ident.to_string());
                self.coletar_use_tree(prefixo, &p.tree, linha);
                prefixo.pop();
            }
            UseTree::Name(n) => {
                self.registrar_use_nome(prefixo, &n.ident.to_string(), linha);
            }
            UseTree::Rename(r) => {
                self.registrar_use_nome(prefixo, &r.ident.to_string(), linha);
            }
            UseTree::Glob(_) => {
                self.referencias.push(ReferenciaModulo {
                    caminho: prefixo.clone(),
                    linha,
                });
            }
            UseTree::Group(g) => {
                for item in &g.items {
                    self.coletar_use_tree(prefixo, item, linha);
                }
            }
        }
    }

    fn registrar_use_nome(&mut self, prefixo: &[String], nome: &str, linha: usize) {
        if nome == "self" && !prefixo.is_empty() {
            self.referencias.push(ReferenciaModulo {
                caminho: prefixo.to_vec(),
                linha,
            });
            return;
        }
        let mut caminho = prefixo.to_vec();
        caminho.push(nome.to_string());
        self.referencias.push(ReferenciaModulo { caminho, linha });
    }

    fn coletar_tokens_macro(&mut self, tokens: TokenStream) {
        let arvores: Vec<TokenTree> = tokens.into_iter().collect();
        let mut indice = 0usize;
        while indice < arvores.len() {
            indice = self.processar_token_macro(&arvores, indice);
        }
    }

    fn processar_token_macro(&mut self, arvores: &[TokenTree], indice: usize) -> usize {
        match &arvores[indice] {
            TokenTree::Group(grupo) => {
                self.coletar_tokens_macro(grupo.stream());
                indice + 1
            }
            TokenTree::Punct(punct) if punct.as_char() == '#' => {
                self.registrar_atributo_macro(arvores, indice, punct.span().start().line);
                indice + 1
            }
            TokenTree::Ident(ident) => self.processar_ident_macro(arvores, indice, ident),
            _ => indice + 1,
        }
    }

    fn processar_ident_macro(
        &mut self,
        arvores: &[TokenTree],
        indice: usize,
        ident: &Ident,
    ) -> usize {
        let nome = ident.to_string();
        self.registrar_use_extern_macro(arvores, indice, &nome);
        self.registrar_cadeia_macro(arvores, indice, ident, &nome)
    }

    fn registrar_use_extern_macro(&mut self, arvores: &[TokenTree], indice: usize, nome: &str) {
        let alvo_indice = if nome == "use" {
            indice + 1
        } else if nome == "extern" && ident_seguinte_e(arvores, indice + 1, "crate") {
            indice + 2
        } else {
            return;
        };
        let Some(TokenTree::Ident(alvo)) = arvores.get(alvo_indice) else {
            return;
        };
        let nome_alvo = alvo.to_string();
        if nome_alvo != "std" || tem_separador_cadeia(arvores, alvo_indice + 1) {
            return;
        }
        self.registrar_referencia_macro(&[nome_alvo], alvo.span().start().line);
    }

    fn registrar_cadeia_macro(
        &mut self,
        arvores: &[TokenTree],
        indice: usize,
        ident: &Ident,
        nome: &str,
    ) -> usize {
        let linha = ident.span().start().line;
        let mut caminho = vec![nome.to_string()];
        let mut atual = indice;
        while tem_separador_cadeia(arvores, atual + 1) {
            let Some(TokenTree::Ident(seguinte)) = arvores.get(atual + 3) else {
                self.registrar_referencia_macro(&caminho, linha);
                return atual + 1;
            };
            caminho.push(seguinte.to_string());
            atual += 3;
        }
        if caminho.len() > 1 || nome == "astro_float" || tem_separador_cadeia(arvores, indice + 1) {
            self.registrar_referencia_macro(&caminho, linha);
        }
        atual + 1
    }

    fn registrar_atributo_macro(&mut self, arvores: &[TokenTree], indice: usize, linha: usize) {
        let mut alvo = indice + 1;
        if matches!(
            arvores.get(alvo),
            Some(TokenTree::Punct(punct)) if punct.as_char() == '!'
        ) {
            alvo += 1;
        }
        let Some(TokenTree::Group(grupo)) = arvores.get(alvo) else {
            return;
        };
        if grupo.delimiter() == Delimiter::Bracket && tokens_contem_allow_ou_expect(grupo.stream())
        {
            self.linhas_allow.push(linha);
        }
    }

    fn registrar_referencia_macro(&mut self, caminho: &[String], linha: usize) {
        self.referencias.push(ReferenciaModulo {
            caminho: caminho.to_vec(),
            linha,
        });
    }
}

fn ident_seguinte_e(arvores: &[TokenTree], posicao: usize, esperado: &str) -> bool {
    matches!(
        arvores.get(posicao),
        Some(TokenTree::Ident(ident)) if ident == esperado
    )
}

fn tem_separador_cadeia(arvores: &[TokenTree], posicao: usize) -> bool {
    let (Some(TokenTree::Punct(primeiro)), Some(TokenTree::Punct(segundo))) =
        (arvores.get(posicao), arvores.get(posicao + 1))
    else {
        return false;
    };
    primeiro.as_char() == ':' && primeiro.spacing() == Spacing::Joint && segundo.as_char() == ':'
}

fn tokens_contem_allow_ou_expect(tokens: proc_macro2::TokenStream) -> bool {
    tokens.into_iter().any(|arvore| match arvore {
        proc_macro2::TokenTree::Ident(ident) => {
            matches!(ident.to_string().as_str(), "allow" | "expect")
        }
        proc_macro2::TokenTree::Group(grupo) => tokens_contem_allow_ou_expect(grupo.stream()),
        _ => false,
    })
}

fn eh_cfg_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if !attr.path().is_ident("cfg") {
            return false;
        }
        attr.meta
            .require_list()
            .is_ok_and(|lista| lista.tokens.to_string().trim() == "test")
    })
}

impl<'ast> Visit<'ast> for ColetorAst {
    fn visit_attribute(&mut self, nodo: &'ast Attribute) {
        self.registrar_attribute(nodo);
        visit::visit_attribute(self, nodo);
    }

    fn visit_item_mod(&mut self, nodo: &'ast ItemMod) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_publico(&nodo.vis, nodo.ident.to_string(), nodo.ident.span());
        visit::visit_item_mod(self, nodo);
    }

    fn visit_item_fn(&mut self, nodo: &'ast ItemFn) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_publico(&nodo.vis, nodo.sig.ident.to_string(), nodo.sig.ident.span());
        self.registrar_fn(nodo.sig.ident.to_string(), nodo.span());
        visit::visit_item_fn(self, nodo);
    }

    fn visit_impl_item_fn(&mut self, nodo: &'ast ImplItemFn) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_publico(&nodo.vis, nodo.sig.ident.to_string(), nodo.sig.ident.span());
        self.registrar_fn(nodo.sig.ident.to_string(), nodo.span());
        visit::visit_impl_item_fn(self, nodo);
    }

    fn visit_trait_item_fn(&mut self, nodo: &'ast TraitItemFn) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_fn(nodo.sig.ident.to_string(), nodo.span());
        visit::visit_trait_item_fn(self, nodo);
    }

    fn visit_item_struct(&mut self, nodo: &'ast ItemStruct) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_publico(&nodo.vis, nodo.ident.to_string(), nodo.ident.span());
        visit::visit_item_struct(self, nodo);
    }

    fn visit_item_enum(&mut self, nodo: &'ast ItemEnum) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_publico(&nodo.vis, nodo.ident.to_string(), nodo.ident.span());
        visit::visit_item_enum(self, nodo);
    }

    fn visit_item_trait(&mut self, nodo: &'ast ItemTrait) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_publico(&nodo.vis, nodo.ident.to_string(), nodo.ident.span());
        visit::visit_item_trait(self, nodo);
    }

    fn visit_item_impl(&mut self, nodo: &'ast ItemImpl) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        visit::visit_item_impl(self, nodo);
    }

    fn visit_item_const(&mut self, nodo: &'ast ItemConst) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_publico(&nodo.vis, nodo.ident.to_string(), nodo.ident.span());
        visit::visit_item_const(self, nodo);
    }

    fn visit_item_static(&mut self, nodo: &'ast ItemStatic) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_publico(&nodo.vis, nodo.ident.to_string(), nodo.ident.span());
        visit::visit_item_static(self, nodo);
    }

    fn visit_item_type(&mut self, nodo: &'ast ItemType) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_publico(&nodo.vis, nodo.ident.to_string(), nodo.ident.span());
        visit::visit_item_type(self, nodo);
    }

    fn visit_item_use(&mut self, nodo: &'ast ItemUse) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        for attr in &nodo.attrs {
            self.registrar_attribute(attr);
        }
        let mut prefixo = Vec::new();
        self.coletar_use_tree(&mut prefixo, &nodo.tree, nodo.span().start().line);
    }

    fn visit_item_extern_crate(&mut self, nodo: &'ast ItemExternCrate) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.referencias.push(ReferenciaModulo {
            caminho: vec![nodo.ident.to_string()],
            linha: nodo.span().start().line,
        });
        visit::visit_item_extern_crate(self, nodo);
    }

    fn visit_path(&mut self, nodo: &'ast Path) {
        let caminho: Vec<String> = nodo.segments.iter().map(|s| s.ident.to_string()).collect();
        if !caminho.is_empty() {
            self.referencias.push(ReferenciaModulo {
                caminho,
                linha: nodo.span().start().line,
            });
        }
        visit::visit_path(self, nodo);
    }

    fn visit_item_macro(&mut self, nodo: &'ast syn::ItemMacro) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        visit::visit_item_macro(self, nodo);
    }

    fn visit_macro(&mut self, nodo: &'ast syn::Macro) {
        self.visit_path(&nodo.path);
        let caminho: Vec<String> = nodo
            .path
            .segments
            .iter()
            .map(|segmento| segmento.ident.to_string())
            .collect();
        if matches!(
            caminho.last().map(String::as_str),
            Some("include" | "include_str" | "include_bytes")
        ) {
            let linha = nodo.path.span().start().line;
            self.macros_inclusao.push((caminho.join("::"), linha));
        }
        self.coletar_tokens_macro(nodo.tokens.clone());
    }
}
