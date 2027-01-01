use proc_macro2::Span;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{
    Attribute, ImplItemFn, ItemEnum, ItemFn, ItemMod, ItemStruct, ItemTrait, ItemUse, Path,
    TraitItemFn, UseTree, Visibility,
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
}

impl ColetorAst {
    pub fn coletar(arquivo: &syn::File) -> Self {
        let mut coletor = Self::default();
        coletor.registrar_allows(&arquivo.attrs);
        coletor.visit_file(arquivo);
        coletor
    }

    fn registrar_allows(&mut self, attrs: &[Attribute]) {
        for attr in attrs {
            if attr.path().is_ident("allow") {
                self.linhas_allow.push(attr.span().start().line);
            }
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
                let mut caminho = prefixo.clone();
                caminho.push(n.ident.to_string());
                self.referencias.push(ReferenciaModulo { caminho, linha });
            }
            UseTree::Rename(r) => {
                let mut caminho = prefixo.clone();
                caminho.push(r.ident.to_string());
                self.referencias.push(ReferenciaModulo { caminho, linha });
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
    fn visit_item_mod(&mut self, nodo: &'ast ItemMod) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_allows(&nodo.attrs);
        visit::visit_item_mod(self, nodo);
    }

    fn visit_item_fn(&mut self, nodo: &'ast ItemFn) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_allows(&nodo.attrs);
        self.registrar_publico(&nodo.vis, nodo.sig.ident.to_string(), nodo.sig.ident.span());
        self.registrar_fn(nodo.sig.ident.to_string(), nodo.span());
        visit::visit_item_fn(self, nodo);
    }

    fn visit_impl_item_fn(&mut self, nodo: &'ast ImplItemFn) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_allows(&nodo.attrs);
        self.registrar_publico(&nodo.vis, nodo.sig.ident.to_string(), nodo.sig.ident.span());
        self.registrar_fn(nodo.sig.ident.to_string(), nodo.span());
        visit::visit_impl_item_fn(self, nodo);
    }

    fn visit_trait_item_fn(&mut self, nodo: &'ast TraitItemFn) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_allows(&nodo.attrs);
        self.registrar_fn(nodo.sig.ident.to_string(), nodo.span());
        visit::visit_trait_item_fn(self, nodo);
    }

    fn visit_item_struct(&mut self, nodo: &'ast ItemStruct) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_allows(&nodo.attrs);
        self.registrar_publico(&nodo.vis, nodo.ident.to_string(), nodo.ident.span());
        visit::visit_item_struct(self, nodo);
    }

    fn visit_item_enum(&mut self, nodo: &'ast ItemEnum) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_allows(&nodo.attrs);
        self.registrar_publico(&nodo.vis, nodo.ident.to_string(), nodo.ident.span());
        visit::visit_item_enum(self, nodo);
    }

    fn visit_item_trait(&mut self, nodo: &'ast ItemTrait) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_allows(&nodo.attrs);
        self.registrar_publico(&nodo.vis, nodo.ident.to_string(), nodo.ident.span());
        visit::visit_item_trait(self, nodo);
    }

    fn visit_item_use(&mut self, nodo: &'ast ItemUse) {
        if eh_cfg_test(&nodo.attrs) {
            return;
        }
        self.registrar_allows(&nodo.attrs);
        let mut prefixo = Vec::new();
        self.coletar_use_tree(&mut prefixo, &nodo.tree, nodo.span().start().line);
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
}
