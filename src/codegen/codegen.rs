use crate::codegen::error::CodegenError;
use crate::codegen::error::CodegenError::Unexpected;
use crate::hir::typed_ast::{TypedExpr, TypedExprKind, TypedProgram, TypedStmt, TypedStmtKind};
use crate::lexer::span::Span;
use crate::lexer::token::Token;
use crate::parser::expression::RangeKind;
use crate::parser::statement::FuncParam;
use crate::parser::types::{BindingPattern, Type};
use crate::typechecker::checker::Checker;
use crate::typechecker::error::BindingKind;
use crate::typechecker::types::Ty;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

pub struct Codegen {
    extern_funcs: HashSet<String>,
    typedefs: Vec<String>,
    fn_type_names: HashMap<String, String>,
    lambda_prototypes: Vec<String>,
    lifted_lambdas: Vec<String>,
    lambda_count: usize,
    is_main: bool,
    scope_defers: Vec<Vec<String>>,
    scopes: Vec<HashMap<String, String>>,
    struct_names: HashSet<String>,
    variant_cases: HashMap<String, (String, bool)>,
    user_funcs: HashSet<String>,
    slice_types: HashSet<String>,
    tuple_types: HashSet<Vec<String>>,
    type_subst: HashMap<String, Ty>,
    generic_decls: HashMap<String, TypedStmt>,
    emitted_monomorphs: HashSet<String>,
    mono_func_prototypes: Vec<String>,
    mono_func_bodies: Vec<String>,
    mono_structs: Vec<String>,
    methods_taking_ref: HashSet<String>,
    var_versions: usize,
    tmp_var_count: usize,
    current_self_type: Option<Ty>,
}

impl Codegen {
    pub fn new() -> Self {
        let mut checker = Checker::default();
        checker.define_builtins();
        Codegen {
            extern_funcs: HashSet::new(),
            typedefs: Vec::new(),
            fn_type_names: HashMap::new(),
            lambda_prototypes: Vec::new(),
            lifted_lambdas: Vec::new(),
            lambda_count: 0,
            is_main: false,
            scope_defers: Vec::new(),
            scopes: Vec::new(),
            struct_names: HashSet::new(),
            variant_cases: HashMap::new(),
            user_funcs: HashSet::new(),
            slice_types: HashSet::new(),
            tuple_types: HashSet::new(),
            type_subst: HashMap::new(),
            generic_decls: HashMap::new(),
            emitted_monomorphs: HashSet::new(),
            mono_func_prototypes: Vec::new(),
            mono_func_bodies: Vec::new(),
            mono_structs: Vec::new(),
            methods_taking_ref: HashSet::new(),
            var_versions: 0,
            tmp_var_count: 0,
            current_self_type: None,
        }
    }

    pub fn c_type(&mut self, ty: &Ty) -> String {
        match ty {
            Ty::Sized { signed: true } => "intptr_t".to_string(),
            Ty::Sized { signed: false } => "uintptr_t".to_string(),
            Ty::Int { bits, signed: true } => format!("int{bits}_t"),
            Ty::Int {
                bits,
                signed: false,
            } => format!("uint{bits}_t"),
            Ty::Float { bits: 32 } => "float".to_string(),
            Ty::Float { bits: 64 } => "double".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::Char => "uint32_t".to_string(),
            Ty::String => "VioString".to_string(),
            Ty::Struct(s) => s.to_string(),
            Ty::Ref { inner, .. } => format!("{}*", self.c_type(inner)),
            Ty::Array(inner) => {
                let inner_c = self.c_type(inner.as_ref());
                self.slice_types.insert(inner_c.clone());
                format!("VioSlice_{}", inner_c)
            }
            Ty::Tuple(inner) => {
                let inner_c = inner.iter().map(|t| self.c_type(&t.1)).collect::<Vec<_>>();

                self.tuple_types.insert(inner_c.clone());

                format!("VioTuple_{}", inner_c.join("_"))
            }
            Ty::Unit => "void".to_string(),
            Ty::Fn { params, ret } => {
                let ret_c = self.c_type(ret);
                let params_c: Vec<String> = params.iter().map(|p| self.c_type(p)).collect();
                let params_str = if params_c.is_empty() {
                    "void".to_string()
                } else {
                    params_c.join(", ")
                };

                let sig_key = format!("{ret_c}({params_str})");
                if let Some(name) = self.fn_type_names.get(&sig_key) {
                    return name.clone();
                }

                let type_name = format!("vio_fn_type_{}", self.fn_type_names.len());
                let typedef_def = format!("typedef {ret_c} (*{type_name})({params_str});");
                self.fn_type_names.insert(sig_key, type_name.clone());
                self.typedefs.push(typedef_def);

                type_name
            }
            Ty::Param(name) => {
                if let Some(inner) = self.type_subst.get(name).cloned() {
                    self.c_type(&inner)
                } else {
                    String::from("MaybeNotRegisteredGenericType")
                }
            }
            Ty::Instantiated { name, args } => {
                let res = format!(
                    "{}_{}",
                    name,
                    args.iter()
                        .map(|t| self.c_type(t))
                        .collect::<Vec<_>>()
                        .join("_")
                );

                if !self.emitted_monomorphs.contains(&res)
                    && let Some(TypedStmtKind::Struct {
                        generic_params,
                        fields,
                        ..
                    }) = self.generic_decls.get(name).map(|n| n.kind.clone())
                {
                    self.emitted_monomorphs.insert(res.clone());

                    let saved_type_subst = self.type_subst.clone();

                    let zipped: HashMap<_, _> =
                        generic_params.into_iter().zip(args.clone()).collect();

                    self.type_subst = zipped;

                    let mut c_fields = Vec::new();

                    for f in fields {
                        let ty = self.c_type(&self.type_param_to_ty(&f.to_func()));
                        c_fields.push(format!("\t{} {}", ty, f.name));
                    }

                    self.mono_structs.push(format!(
                        "typedef struct {{\n{};\n}} {};",
                        c_fields.join(";\n"),
                        res
                    ));

                    self.type_subst = saved_type_subst;
                }

                res
            }
            Ty::Infer => "int64_t".to_string(),
            _ => "unknown".to_string(),
        }
    }

    pub fn emit_program(&mut self, prg: TypedProgram) -> Result<String, CodegenError> {
        // 1. Extern-functions

        for s in &prg.declarations {
            if let TypedStmtKind::Func {
                name,
                generic_params,
                ..
            } = &s.kind
            {
                if !generic_params.is_empty() {
                    self.user_funcs.insert(name.clone());
                    self.generic_decls.insert(name.clone(), s.clone());
                } else {
                    self.user_funcs.insert(name.clone());
                }
            }

            if let TypedStmtKind::Extend {
                target, methods, ..
            } = &s.kind
            {
                for method in methods {
                    if let TypedStmtKind::Func { name, params, .. } = &method.kind
                        && let Some(first) = params.first()
                        && first.is_ref
                    {
                        let c_name = format!("vio_user_{}_{}", self.type_to_prefix(target), name);
                        self.methods_taking_ref.insert(c_name);
                    }
                }
            }

            match &s.kind {
                TypedStmtKind::ExternFunc { name, .. } => {
                    self.extern_funcs.insert(name.clone());
                }
                TypedStmtKind::Struct {
                    name,
                    generic_params,
                    ..
                } => {
                    if !generic_params.is_empty() {
                        self.generic_decls.insert(name.clone(), s.clone());
                    }
                    self.struct_names.insert(name.clone());
                }
                TypedStmtKind::Enum { name, cases } => {
                    for c in cases {
                        self.variant_cases
                            .insert(c.name.clone(), (name.clone(), c.payload.is_some()));
                    }
                }
                _ => {}
            }
        }

        let mut lines: Vec<String> = vec!["#include \"vio_runtime.h\"\n".to_string()];
        let mut global_defines: Vec<String> = Vec::new();

        // 2. Constant variables (#define)

        for s in &prg.declarations {
            if let TypedStmtKind::Const { name, value, .. } = s.kind.clone() {
                let val_str = self.emit_expression(&value)?;

                global_defines.push(format!("#define {} {}", name, val_str))
            }
        }

        if !global_defines.is_empty() {
            lines.extend(global_defines);
            lines.push("\n".to_string())
        }

        // 3. Structs and Enums

        for s in &prg.declarations {
            match s.kind {
                TypedStmtKind::Struct {
                    ref generic_params, ..
                } if generic_params.is_empty() => lines.push(self.emit_statement(s)?),
                TypedStmtKind::Enum { .. } => lines.push(self.emit_statement(s)?),
                _ => {}
            }
        }

        // 4. First pass over functions and extend-blocks

        for s in &prg.declarations {
            match &s.kind {
                TypedStmtKind::Func {
                    name,
                    generic_params,
                    params,
                    return_type,
                    ..
                } if name != "main" && generic_params.is_empty() => {
                    let c_name = if name.starts_with("vio_") {
                        name.clone()
                    } else {
                        format!("vio_user_{}", name)
                    };

                    let ret_str = self.c_type(return_type);
                    let params_str = self.format_params(params);
                    lines.push(format!("{ret_str} {c_name}({params_str});"));
                }
                TypedStmtKind::Extend {
                    target, methods, ..
                } => {
                    self.current_self_type = Some(target.clone());
                    for method in methods {
                        if let TypedStmtKind::Func {
                            name,
                            params,
                            return_type,
                            ..
                        } = &method.kind
                        {
                            let c_name =
                                format!("vio_user_{}_{}", self.type_to_prefix(target), name);
                            let ret_str = self.c_type(return_type);
                            let params_str = self.format_params(params);
                            lines.push(format!("{ret_str} {c_name}({params_str});"));
                        }
                    }
                    self.current_self_type = None;
                }
                _ => {}
            }
        }

        lines.push("\n".to_string());

        // 5. Second pass over functions (pls don't make forward declaration in your PLs)

        for s in &prg.declarations {
            match &s.kind {
                TypedStmtKind::Struct { generic_params, .. } if !generic_params.is_empty() => {
                    continue;
                }
                TypedStmtKind::Const { .. }
                | TypedStmtKind::Struct { .. }
                | TypedStmtKind::Enum { .. } => continue,
                TypedStmtKind::Func { generic_params, .. } if !generic_params.is_empty() => {
                    continue;
                }
                TypedStmtKind::Func { name, body, .. } if name == "main" => {
                    self.is_main = true;
                    lines.push("int main(void) {".to_string());
                    lines.push(self.emit_block(body)?);
                    lines.push("    return 0;".to_string());
                    lines.push("}".to_string());
                    self.is_main = false;
                }
                _ => {
                    let stmt = self.emit_statement(s)?;
                    for line in stmt.lines() {
                        lines.push(line.to_string());
                    }
                }
            }
        }

        // 6. Main function

        if !prg.main.is_empty() {
            lines.push("int main(void) {".to_string());
            lines.push(self.emit_block(&prg.main)?);
            lines.push("    return 0;".to_string());
            lines.push("}".to_string());
        } else if prg.main.is_empty()
            && !prg
                .declarations
                .iter()
                .any(|d| matches!(&d.kind, TypedStmtKind::Func { name, .. } if name == "main"))
        {
            lines.push("int main(void) {\n    return 0;\n}".to_string());
        }

        let mut final_lines = Vec::new();
        final_lines.push("#include \"vio_runtime.h\"\n".to_string());

        // 7. Tuple headers (Fucking forward declaration)
        for tys in &self.tuple_types {
            let name = format!("VioTuple_{}", tys.join("_"));
            final_lines.push(format!("typedef struct {name} {name};\n"));
        }

        if !self.mono_structs.is_empty() {
            final_lines.extend(self.mono_structs.clone());
            final_lines.push("\n".to_string());
        }

        // 8. Slices

        for slice_ty in &self.slice_types {
            final_lines.push(format!(
                "typedef struct {{\n    int64_t len;\n    {slice_ty}* data;\n}} VioSlice_{slice_ty};"
            ));
        }
        final_lines.push("\n".to_string());

        // 9. Tuples

        for tys in &self.tuple_types {
            let name = format!("VioTuple_{}", tys.join("_"));
            let fields = tys
                .iter()
                .enumerate()
                .map(|(i, t)| format!(" {} _{};", t, i))
                .collect::<Vec<_>>()
                .join("\n");

            final_lines.push(format!("struct {name} {{\n{fields}\n}};\n",))
        }

        if !self.typedefs.is_empty() {
            final_lines.extend(self.typedefs.clone());
            final_lines.push("\n".to_string());
        }

        if !self.lambda_prototypes.is_empty() {
            final_lines.extend(self.lambda_prototypes.clone());
            final_lines.push("\n".to_string());
        }

        if !self.mono_func_prototypes.is_empty() {
            final_lines.extend(self.mono_func_prototypes.clone());
            final_lines.push("\n".to_string());
        }

        final_lines.extend(lines.into_iter().skip(1));

        if !self.mono_func_bodies.is_empty() {
            final_lines.extend(self.mono_func_bodies.clone());
            final_lines.push("\n".to_string());
        }

        if !self.lifted_lambdas.is_empty() {
            final_lines.extend(self.lifted_lambdas.clone());
            final_lines.push("\n".to_string());
        }

        let mut res = final_lines.join("\n");
        res.push('\n');
        Ok(res)
    }

    pub fn emit_expression(&mut self, expr: &TypedExpr) -> Result<String, CodegenError> {
        Ok(match &expr.kind {
            TypedExprKind::IntLiteral { val } => val.to_string(),
            TypedExprKind::FloatLiteral { val } => {
                if val.fract() == 0.0 {
                    format!("{val:.1}")
                } else {
                    val.to_string()
                }
            }
            TypedExprKind::BoolLiteral { val } => val.to_string(),
            TypedExprKind::StringLiteral { val } => {
                let escaped = val.escape_default().to_string();
                let byte_len = val.len();
                format!("vio_str_from_literal(\"{}\", {})", escaped, byte_len)
            }
            TypedExprKind::CharLiteral { val } => {
                format!("((uint32_t){:#X}U)", *val as u32)
            }
            TypedExprKind::StructLiteral { fields, .. } => {
                if fields.is_empty() {
                    return Ok(format!("({}){{0}}", self.c_type(&expr.ty)));
                }

                let mut c_fields = Vec::new();

                for f in fields {
                    let f_val = self.emit_expression(&f.field_val)?;
                    c_fields.push(format!(".{} = {}", f.field_name, f_val));
                }

                format!("({}){{ {} }}", self.c_type(&expr.ty), c_fields.join(", "))
            }
            TypedExprKind::Prefix { operator, right } => {
                if matches!(operator, Token::BitAnd) {
                    return Ok(format!("&{}", self.emit_expression(right.as_ref())?));
                }
                format!(
                    "{}{}",
                    self.correlate_operator(operator)?,
                    self.emit_expression(right.as_ref())?
                )
            }
            TypedExprKind::Infix {
                left,
                operator,
                right,
            } => {
                if matches!(operator, Token::Add) && left.ty == Ty::String && right.ty == Ty::String
                {
                    return Ok(format!(
                        "vio_str_concat({}, {})",
                        self.emit_expression(left.as_ref())?,
                        self.emit_expression(right.as_ref())?
                    ));
                }

                if matches!(operator, Token::Power) {
                    return Ok(format!(
                        "pow({}, {})",
                        self.emit_expression(left.as_ref())?,
                        self.emit_expression(right.as_ref())?
                    ));
                }

                format!(
                    "({} {} {})",
                    self.emit_expression(left.as_ref())?,
                    self.correlate_operator(operator)?,
                    self.emit_expression(right.as_ref())?
                )
            }
            TypedExprKind::Postfix { left, operator } => {
                format!(
                    "{}{}",
                    self.emit_expression(left.as_ref())?,
                    self.correlate_operator(operator)?
                )
            }
            TypedExprKind::Index { left, index } => {
                let left_str = self.emit_expression(left.as_ref())?;

                if matches!(expr.ty, Ty::Array(_))
                    && let TypedExprKind::Range { start, end, .. } = &index.kind
                {
                    let start_c = start
                        .as_ref()
                        .map(|s| self.emit_expression(s).unwrap())
                        .unwrap_or("0".to_string());

                    let end_c = end
                        .as_ref()
                        .map(|e| self.emit_expression(e).unwrap())
                        .unwrap_or(format!("{left_str}.len"));

                    let inner_ty = match &left.ty {
                        Ty::Array(inner) => inner.as_ref(),
                        _ => unreachable!(),
                    };

                    let c_elem_type = self.c_type(inner_ty);

                    self.slice_types.insert(c_elem_type.clone());

                    return Ok(format!(
                        "(VioSlice_{c_elem_type}){{\n    .len = ({end_c}) - ({start_c}),\n    .data = {left_str}.data + ({start_c})\n }}"
                    ));
                }

                let index_str = self.emit_expression(index.as_ref())?;

                if matches!(left.ty, Ty::String) {
                    format!("vio_str_get({}, {})", left_str, index_str)
                } else if matches!(left.ty, Ty::Tuple(_)) {
                    format!("{}._{}", left_str, index_str)
                } else {
                    format!("{}.data[{}]", left_str, index_str)
                }
            }
            TypedExprKind::Identifier { name, is_ref } => {
                if let Some((variant_name, false)) = self.variant_cases.get(name) {
                    return Ok(format!(
                        "({}){{ .tag = VIO_TAG_{}_{} }}",
                        variant_name, variant_name, name
                    ));
                }

                let clean = self.resolve_var_name(name);

                if *is_ref {
                    format!("(*{})", clean)
                } else {
                    clean
                }
            }
            TypedExprKind::Call {
                function,
                args,
                generic_types,
            } => {
                if let TypedExprKind::Identifier { name, .. } = &function.kind
                    && let Some((variant_name, true)) = self.variant_cases.get(name).cloned()
                {
                    let val_str = self.emit_expression(&args[0])?;
                    return Ok(format!(
                        "({}){{ .tag = VIO_TAG_{}_{}, .data = {{ .{} = {} }} }}",
                        variant_name, variant_name, name, name, val_str
                    ));
                }

                if let TypedExprKind::Identifier { name, .. } = &function.kind
                    && (name == "print" || name == "println")
                    && args.len() == 1
                {
                    let suffix = match &args[0].ty {
                        Ty::Sized { signed: true } | Ty::Int { .. } => "int",
                        Ty::Sized { signed: false } => "uint",
                        Ty::Float { bits: _ } => "float",
                        Ty::Bool => "bool",
                        Ty::String => "string",
                        Ty::Char => "char",
                        _ => {
                            return Err(CodegenError::Unsupported(format!(
                                "print for {:?}",
                                args[0].ty
                            )));
                        }
                    };
                    let a = self.emit_expression(&args[0])?;
                    return Ok(format!("vio_{name}_{suffix}({a})"));
                }

                if let TypedExprKind::Identifier { name, .. } = &function.kind
                    && name == "scanln"
                    && args.is_empty()
                {
                    return Ok("vio_scanln()".to_string());
                }

                let f = self.emit_expression(function.as_ref())?;
                let c_fn_name = if self.user_funcs.contains(&f) {
                    let monomorphed_types = if !generic_types.is_empty() {
                        generic_types
                            .iter()
                            .map(|t| self.type_to_prefix(t).to_string())
                            .collect::<Vec<_>>()
                            .join("_")
                    } else {
                        String::new()
                    };

                    format!(
                        "vio_user_{}{}",
                        f,
                        if !monomorphed_types.is_empty() {
                            format!("_{}", monomorphed_types)
                        } else {
                            String::new()
                        }
                    )
                } else {
                    f.clone()
                };

                if !generic_types.is_empty() && !self.emitted_monomorphs.contains(&c_fn_name) {
                    self.emitted_monomorphs.insert(c_fn_name.clone());
                    let generic = self.generic_decls.get(&f);

                    if let Some(fun) = generic
                        && let TypedStmtKind::Func {
                            generic_params,
                            params,
                            return_type,
                            body,
                            ..
                        } = fun.kind.clone()
                    {
                        let map: HashMap<_, _> = generic_params
                            .into_iter()
                            .zip(generic_types.clone())
                            .collect();

                        let saved_type_subst = self.type_subst.clone();
                        let saved_scopes = self.scopes.clone();
                        let saved_main = self.is_main;

                        self.type_subst = map;
                        self.scopes = vec![HashMap::new()];
                        self.is_main = false;

                        let ret = self.c_type(&return_type);
                        let params_c = self.format_params(&params);
                        self.mono_func_prototypes
                            .push(format!("{} {}({});", ret, c_fn_name, params_c));

                        let func_c = self.emit_function_custom(
                            c_fn_name.clone(),
                            &params,
                            &return_type,
                            &body,
                        )?;

                        self.mono_func_bodies.push(func_c);

                        self.is_main = saved_main;
                        self.scopes = saved_scopes;
                        self.type_subst = saved_type_subst;
                    }
                }

                let a = args
                    .iter()
                    .map(|arg| self.emit_expression(arg))
                    .collect::<Result<Vec<_>, _>>()?
                    .join(", ");

                format!("{}({})", c_fn_name, a)
            }
            TypedExprKind::MethodCall { object, name, args } => {
                if let TypedExprKind::Identifier { name: obj_name, .. } = &object.kind
                    && let Some((variant_name, true)) = self.variant_cases.get(name).cloned()
                    && variant_name == *obj_name
                {
                    let val_str = self.emit_expression(&args[0])?;
                    return Ok(format!(
                        "({}){{ .tag = VIO_TAG_{}_{}, .data = {{ .{} = {} }} }}",
                        variant_name, variant_name, name, name, val_str
                    ));
                }

                let (c_fn_name, is_static) =
                    if let TypedExprKind::Identifier { name: obj_name, .. } = &object.kind {
                        if self.struct_names.contains(obj_name) {
                            (format!("vio_user_{}_{}", obj_name, name), true)
                        } else {
                            (
                                format!("vio_user_{}_{}", self.type_to_prefix(&object.ty), name),
                                false,
                            )
                        }
                    } else {
                        (
                            format!("vio_user_{}_{}", self.type_to_prefix(&object.ty), name),
                            false,
                        )
                    };

                let mut all_args = Vec::new();
                if !is_static {
                    let obj_expr = self.emit_expression(object.as_ref())?;
                    if self.methods_taking_ref.contains(&c_fn_name)
                        && !matches!(object.ty, Ty::Ref { .. })
                    {
                        all_args.push(format!("&{}", obj_expr))
                    } else {
                        all_args.push(obj_expr)
                    }
                }
                for a in args {
                    all_args.push(self.emit_expression(a)?);
                }

                format!("{}({})", c_fn_name, all_args.join(", "))
            }
            TypedExprKind::Field { object, name } => {
                if let TypedExprKind::Identifier { name: obj_name, .. } = &object.kind
                    && let Some((var_name, false)) = self.variant_cases.get(name)
                    && var_name == obj_name
                {
                    return Ok(format!(
                        "({}){{ .tag = VIO_TAG_{}_{} }}",
                        var_name, var_name, name
                    ));
                }

                if let Ty::Tuple(elems) = &object.ty {
                    if let Some(idx) = elems
                        .iter()
                        .position(|(label, _)| label.as_deref() == Some(name.as_str()))
                    {
                        return Ok(format!("{}._{}", self.emit_expression(object)?, idx));
                    } else if let Ok(index) = name.parse::<usize>() {
                        return Ok(format!("{}._{}", self.emit_expression(object)?, index));
                    }
                }

                format!("{}.{}", self.emit_expression(object)?, name)
            }
            TypedExprKind::Lambda {
                params,
                return_ty,
                body,
            } => {
                let lambda_name = format!("vio_lambda_{}", self.lambda_count);
                self.lambda_count += 1;

                let ret_ty = return_ty.clone().unwrap_or(Ty::Unit);
                let ret_c = self.c_type(&ret_ty);

                let param_tys = match &expr.ty {
                    Ty::Fn { params, .. } => params.clone(),
                    _ => vec![Ty::Sized { signed: true }; params.len()],
                };

                let mut param_strs = Vec::new();
                for (p, ty) in params.iter().zip(param_tys.iter()) {
                    param_strs.push(format!(
                        "{} {}",
                        self.c_type(ty),
                        p.name.replace("$", "_arg_")
                    ));
                }
                let param_list = if param_strs.is_empty() {
                    "void".to_string()
                } else {
                    param_strs.join(", ")
                };

                let body_c = if ret_ty != Ty::Unit {
                    let has_explicit_return = Self::does_block_return(body);

                    if !has_explicit_return && let Some((last, init)) = body.split_last() {
                        let mut lines = Vec::new();
                        for s in init {
                            lines.push(format!("    {}", self.emit_statement(s)?));
                        }
                        if let TypedStmtKind::Expression(expr) = &last.kind {
                            lines.push(format!("    return {};", self.emit_expression(expr)?));
                        } else {
                            lines.push(format!("    {}", self.emit_statement(last)?));
                        }
                        lines.join("\n")
                    } else {
                        self.emit_block(body)?
                    }
                } else {
                    self.emit_block(body)?
                };

                self.lambda_prototypes
                    .push(format!("static {ret_c} {lambda_name}({param_list});"));
                self.lifted_lambdas.push(format!(
                    "static {ret_c} {lambda_name}({param_list}) {{\n{body_c}\n}}\n"
                ));

                lambda_name
            }
            TypedExprKind::If {
                condition,
                then_block,
                else_if,
                else_block,
                ..
            } => {
                let cond_c = self.emit_expression(condition)?;

                if expr.ty == Ty::Unit {
                    let then_c = self.emit_block(then_block)?;
                    let mut elifs_c = Vec::new();

                    for elif in else_if {
                        let cond = self.emit_expression(&elif.condition)?;
                        let body = self.emit_block(&elif.block)?;
                        elifs_c.push(format!("else if ({}) {{\n{}\n}}", cond, body));
                    }

                    let else_c = if !else_block.is_empty() {
                        format!("else {{\n{}\n}}", self.emit_block(else_block)?)
                    } else {
                        String::new()
                    };

                    return Ok(format!(
                        "({{\n    if ({}) {{\n{}\n    }} {} {}\n}})",
                        cond_c,
                        then_c,
                        elifs_c.join(" "),
                        else_c
                    ));
                }

                let res_c_type = self.c_type(&expr.ty);
                let res_var = format!("_vio_res_{}", self.lambda_count);
                self.lambda_count += 1;

                let cond_c = self.emit_expression(condition)?;
                let if_branch_c = format!(
                    "if ({}) {{\n        {}\n    }}",
                    cond_c,
                    self.emit_assigning_block(then_block, &res_var)?
                );

                let mut elifs_c = Vec::new();
                for elif in else_if {
                    let cond = self.emit_expression(&elif.condition)?;

                    let body = self.emit_assigning_block(&elif.block, &res_var)?;

                    elifs_c.push(format!("else if ({}) {{\n        {}\n    }}", cond, body));
                }

                let mut else_branch = String::new();
                if !else_block.is_empty() {
                    else_branch = format!(
                        "else {{\n        {}\n    }}\n",
                        self.emit_assigning_block(else_block, &res_var)?
                    );
                }

                format!(
                    "({{\n    {} {};\n\n    {} {} {}\n    {};\n}})",
                    res_c_type,
                    res_var,
                    if_branch_c,
                    elifs_c.join("\n"),
                    else_branch,
                    res_var
                )
            }
            TypedExprKind::Match { target, arms } => {
                let variant_name = match &target.ty {
                    Ty::Struct(name) => name.clone(),
                    _ => {
                        return Err(CodegenError::Unsupported(
                            "Non-struct match target".to_string(),
                        ));
                    }
                };

                let res_c_type = self.c_type(&expr.ty);

                let target_var = format!("_vio_match_target_{}", self.lambda_count);
                let res_var = format!("_vio_match_res_{}", self.lambda_count);

                self.lambda_count += 1;

                let target_val_str = self.emit_expression(target.as_ref())?;
                let mut cases_c = Vec::new();

                for arm in arms {
                    let (case_name, bind_var) = match &arm.pattern.kind {
                        TypedExprKind::Identifier { name, .. }
                        | TypedExprKind::Field { name, .. } => (name.clone(), None),
                        TypedExprKind::Call { function, args, .. } => {
                            let name = match &function.kind {
                                TypedExprKind::Identifier { name, .. } => name.clone(),
                                _ => unreachable!(),
                            };
                            let (bind, ty) = match &args[0] {
                                TypedExpr {
                                    kind: TypedExprKind::Identifier { name: b, .. },
                                    ty,
                                    ..
                                } => (b.clone(), ty),
                                _ => unreachable!(),
                            };
                            (name, Some((bind, ty)))
                        }
                        TypedExprKind::MethodCall { name, args, .. } => {
                            let (bind, ty) = match &args[0] {
                                TypedExpr {
                                    kind: TypedExprKind::Identifier { name: b, .. },
                                    ty,
                                    ..
                                } => (b.clone(), ty),
                                _ => unreachable!(),
                            };
                            (name.clone(), Some((bind, ty)))
                        }
                        _ => {
                            return Err(CodegenError::Unsupported(
                                "Pattern shape in codegen".to_string(),
                            ));
                        }
                    };

                    let tag_name = if case_name != "_" {
                        format!("VIO_TAG_{}_{}", variant_name, case_name)
                    } else {
                        "default".to_string()
                    };

                    let mut arm_lines = Vec::new();

                    if let Some((var, p_ty)) = bind_var {
                        let payload_c_ty = self.c_type(p_ty);
                        arm_lines.push(format!(
                            "    {} {} = {}.data.{};",
                            payload_c_ty, var, target_var, case_name
                        ));
                    }

                    if let TypedExprKind::Block { body } = &arm.body.kind {
                        if let Some((last, init)) = body.split_last() {
                            for stmt in init {
                                arm_lines.push(format!("    {}", self.emit_statement(stmt)?));
                            }
                            if let TypedStmtKind::Expression(expr) = &last.kind {
                                let val = self.emit_expression(expr)?;
                                arm_lines.push(format!("    {} = {};", res_var, val));
                            } else {
                                arm_lines.push(format!("    {}", self.emit_statement(last)?));
                            }
                        }
                    } else {
                        let val = self.emit_expression(&arm.body)?;
                        arm_lines.push(format!("        {} = {};", res_var, val));
                    }

                    arm_lines.push("        break;".to_string());
                    cases_c.push(if tag_name != "default" {
                        format!("case {}: {{\n{}\n    }}", tag_name, arm_lines.join("\n"))
                    } else {
                        format!("    {}: {{\n{}\n    }}", tag_name, arm_lines.join("\n"))
                    });
                }

                format!(
                    "({{\n{} {} = {};\n{} {};\nswitch ({}.tag) {{\n    {}\n}}\n{};\n}})",
                    self.c_type(&target.ty),
                    target_var,
                    target_val_str,
                    res_c_type,
                    res_var,
                    target_var,
                    cases_c.join("    \n    "),
                    res_var
                )
            }
            TypedExprKind::Block { body } => {
                let res_var = format!("_vio_block_{}", self.lambda_count);
                self.lambda_count += 1;
                let res_c_ty = self.c_type(&expr.ty);

                let body_c = self.emit_assigning_block(body, &res_var)?;
                format!(
                    "({{\n    {} {};\n{}\n    {};\n}})",
                    res_c_ty, res_var, body_c, res_var
                )
            }
            TypedExprKind::ArrayLiteral { values } => {
                let c_vals = values
                    .iter()
                    .map(|expr| self.emit_expression(expr))
                    .collect::<Result<Vec<_>, _>>()?
                    .join(", ");

                let elem_c_type = match &expr.ty {
                    Ty::Array(inner) => self.c_type(inner.as_ref()),
                    _ => "int64_t".to_string(),
                };

                self.slice_types.insert(elem_c_type.clone());

                format!(
                    "(VioSlice_{}) {{ .data = ({}[]){{ {} }}, .len = {} }}",
                    elem_c_type,
                    elem_c_type,
                    c_vals,
                    values.len()
                )
            }
            TypedExprKind::TupleLiteral { values, .. } => {
                let c_vals = values
                    .iter()
                    .map(|expr| self.emit_expression(expr))
                    .collect::<Result<Vec<_>, _>>()?;

                let c_types = values
                    .iter()
                    .map(|expr| self.c_type(&expr.ty))
                    .collect::<Vec<_>>();

                self.tuple_types.insert(c_types.clone());

                if !values.is_empty() {
                    format!(
                        "(VioTuple_{}) {{ {} }}",
                        c_types.join("_"),
                        c_vals.join(", "),
                    )
                } else {
                    format!("(VioTuple_{}) {{ 0 }}", c_types.join("_"),)
                }
            }
            _ => {
                return Err(CodegenError::Unsupported(format!(
                    "this expression: {:?}",
                    expr
                )));
            }
        })
    }

    pub fn emit_statement(&mut self, stmt: &TypedStmt) -> Result<String, CodegenError> {
        Ok(match &stmt.kind {
            TypedStmtKind::Let { pattern, ty, value }
            | TypedStmtKind::Var { pattern, ty, value } => {
                let val_str = self.emit_expression(value)?;

                let names = match pattern {
                    BindingPattern::Ident(name) => vec![name.clone()],
                    BindingPattern::Tuple(names) => names.clone(),
                };

                if names.len() == 1 {
                    let name = names[0].clone();

                    let is_shadowed = self.scopes.iter().any(|scope| scope.contains_key(&name));

                    if is_shadowed {
                        let c_name = format!("{}_{}", name, self.var_versions);
                        self.var_versions += 1;

                        self.scopes
                            .last_mut()
                            .unwrap()
                            .insert(name.clone(), c_name.clone());

                        format!("{} {} = {};", self.c_type(ty), c_name, val_str)
                    } else {
                        self.scopes
                            .last_mut()
                            .unwrap()
                            .insert(name.clone(), name.clone());
                        format!("{} {} = {};", self.c_type(ty), name, val_str)
                    }
                } else {
                    let mut lines = Vec::new();

                    let tmp_name = format!("_tmp{}", self.tmp_var_count);

                    self.tmp_var_count += 1;

                    lines.push(format!("{} {} = {};", self.c_type(ty), tmp_name, val_str));

                    let elem_tys = match ty {
                        Ty::Tuple(tys) => tys.clone(),
                        _ => unreachable!("Destructuring non-tuple type"),
                    };

                    for (i, name) in names.iter().enumerate() {
                        let is_shadowed = self.scopes.iter().any(|scope| scope.contains_key(name));

                        let c_name = if is_shadowed {
                            let n = format!("{}_{}", name, self.var_versions);
                            self.var_versions += 1;
                            n
                        } else {
                            name.clone()
                        };

                        self.scopes
                            .last_mut()
                            .unwrap()
                            .insert(name.clone(), c_name.clone());

                        let elem_c_ty = self.c_type(&elem_tys[i].1);

                        lines.push(format!("{} {} = {}._{};", elem_c_ty, c_name, tmp_name, i));
                    }

                    lines.join("\n")
                }
            }
            TypedStmtKind::Const { name, ty, value } => {
                let val_str = self.emit_expression(value)?;
                format!("{} {} = {};", self.c_type(ty), name, val_str)
            }
            TypedStmtKind::Return { value } => {
                let mut val_str = String::new();
                if let Some(expr) = value {
                    val_str = format!(" {}", self.emit_expression(expr)?);
                }
                if self.is_main && value.is_none() {
                    "return 0;".to_string()
                } else {
                    format!("return{};", val_str)
                }
            }
            TypedStmtKind::Defer { .. } => String::new(),
            TypedStmtKind::ExternFunc {
                name,
                params,
                return_type,
                ..
            } => {
                let parameters = self.format_params(params);
                format!(
                    "extern {} {}({});",
                    self.c_type(return_type),
                    name,
                    parameters
                )
            }
            TypedStmtKind::Expression(expr) => {
                if let TypedExprKind::If {
                    condition,
                    then_block,
                    else_if,
                    else_block,
                    ..
                } = &expr.kind
                {
                    let cond_c = self.emit_expression(condition.as_ref())?;

                    let then_c = self.emit_block(then_block)?;

                    let mut res = format!("if ({}) {{\n{}\n}}", cond_c, then_c);

                    for elif in else_if {
                        let elif_cond = self.emit_expression(&elif.condition)?;
                        let elif_block = self.emit_block(&elif.block)?;

                        res.push_str(&format!(" else if ({}) {{\n{}\n}}", elif_cond, elif_block));
                    }

                    if !else_block.is_empty() {
                        let else_body = self.emit_block(else_block)?;

                        res.push_str(&format!(" else {{\n{}\n}}", else_body))
                    }

                    res
                } else {
                    format!("{};", self.emit_expression(expr)?)
                }
            }
            TypedStmtKind::While { condition, body } => {
                let cond = self.emit_expression(condition)?;
                let body = self.emit_block(body)?;
                format!("while ({}) {{\n{}\n}}", cond, body)
            }
            TypedStmtKind::ForRange {
                variable,
                iterable,
                body,
            } => {
                let (start, end, cmp) = match &iterable.kind {
                    TypedExprKind::Range {
                        start,
                        end,
                        range_kind,
                    } => (
                        start
                            .as_ref()
                            .map_or(Ok("0".to_string()), |s| self.emit_expression(s))?,
                        end.as_ref().map_or(
                            Err(CodegenError::Unsupported("Open ranges".to_string())),
                            |e| self.emit_expression(e),
                        )?,
                        if matches!(range_kind, RangeKind::Inclusive) {
                            "<="
                        } else {
                            "<"
                        },
                    ),
                    _ => {
                        return Err(CodegenError::Unsupported(
                            "For-loop expects a range".to_string(),
                        ));
                    }
                };
                self.scopes.push(HashMap::new());
                self.scopes
                    .last_mut()
                    .unwrap()
                    .insert(variable.clone(), variable.clone());

                let body_str = self.emit_block(body)?;

                self.scopes.pop();

                format!(
                    "for (int64_t {} = {}; {} {} {}; {}++) {{\n{}\n}}",
                    variable, start, variable, cmp, end, variable, body_str
                )
            }
            TypedStmtKind::Repeat { body, .. } => {
                let body_c = self.emit_block(body)?;

                format!("for (;;) {{\n    {body_c}\n}}")
            }
            TypedStmtKind::Break => "break;".to_string(),
            TypedStmtKind::Continue => "continue;".to_string(),
            TypedStmtKind::Func {
                name,
                params,
                return_type,
                body,
                ..
            } => {
                let c_name = if name == "main"
                    || name.starts_with("vio_")
                    || self.extern_funcs.contains(name)
                {
                    name.clone()
                } else {
                    format!("vio_user_{}", name)
                };

                self.emit_function_custom(c_name, params, return_type, body)?
            }
            TypedStmtKind::Struct { name, fields, .. } => {
                let mut c_fields = Vec::new();

                for f in fields {
                    let ty = self.c_type(&self.type_param_to_ty(&f.to_func()));
                    c_fields.push(format!("\t{} {}", ty, f.name));
                }

                format!("typedef struct {{\n{};\n}} {};", c_fields.join(";\n"), name)
            }
            TypedStmtKind::Extend {
                target, methods, ..
            } => {
                self.current_self_type = Some(target.clone());

                let mut lines = Vec::new();
                for method in methods {
                    if let TypedStmtKind::Func {
                        name,
                        params,
                        return_type,
                        body,
                        ..
                    } = &method.kind
                    {
                        let c_name = format!("vio_user_{}_{}", self.type_to_prefix(target), name);
                        lines.push(self.emit_function_custom(c_name, params, return_type, body)?);
                    }
                }

                self.current_self_type = None;

                lines.join("\n")
            }
            TypedStmtKind::Enum { name, cases } => {
                let mut c_cases = Vec::new();
                for case in cases {
                    c_cases.push(format!("VIO_TAG_{}_{}", name, case.name));
                }
                let tag_name = format!("vio_tag_{}", name);

                let mut union_states = Vec::new();
                for case in cases {
                    if let Some(ty) = &case.payload {
                        let param_ty_wrapper = &FuncParam {
                            name: "".to_string(),
                            annotated_name: "".to_string(),
                            param_type: ty.clone(),
                            span: Span::default(),
                            kind: BindingKind::Param,
                            is_ref: false,
                        };

                        let c_ty = self.c_type(&self.type_param_to_ty(param_ty_wrapper));

                        union_states.push(format!("{} {}", c_ty, case.name));
                    }
                }

                let mut res = Vec::new();

                res.push(format!(
                    "typedef enum {{\n    {}\n}} {};\n",
                    c_cases.join(",\n    "),
                    tag_name
                ));

                if union_states.is_empty() {
                    res.push(format!(
                        "typedef struct {{\n    {} tag;\n}} {};\n",
                        tag_name, name
                    ));
                } else {
                    res.push(format!(
                        "typedef struct {{\n    {} tag;\n    union {{\n        {};\n    }} data;\n}} {};\n",
                        tag_name, union_states.join(";\n        "), name
                    ));
                }
                res.join("\n")
            }
            _ => {
                return Err(CodegenError::Unsupported(format!(
                    "this statement: {:?}",
                    stmt.kind
                )));
            }
        })
    }

    fn emit_function_custom(
        &mut self,
        c_name: String,
        params: &[FuncParam],
        return_type: &Ty,
        body: &[TypedStmt],
    ) -> Result<String, CodegenError> {
        let ret = if c_name == "main" {
            "int".to_string()
        } else {
            self.c_type(return_type)
        };
        let parameters = self.format_params(params);
        let parameters = if parameters.is_empty() && c_name == "main" {
            "void".to_string()
        } else {
            parameters
        };

        self.scopes.push(HashMap::new());

        for p in params {
            self.scopes
                .last_mut()
                .unwrap()
                .insert(p.name.clone(), p.name.clone());
        }

        let body_str = if ret != "void" {
            let has_explicit_return = Self::does_block_return(body);

            if !has_explicit_return && let Some((last, init)) = body.split_last() {
                let mut lines = Vec::new();

                for s in init {
                    lines.push(format!("    {}", self.emit_statement(s)?));
                }

                if let TypedStmtKind::Expression(expr) = &last.kind {
                    lines.push(format!("    return {};", self.emit_expression(expr)?));
                } else {
                    lines.push(format!("    {}", self.emit_statement(last)?));
                }

                lines.join("\n")
            } else {
                self.emit_block(body)?
            }
        } else {
            self.emit_block(body)?
        };

        self.scopes.pop();

        Ok(format!("{ret} {c_name}({parameters}) {{\n{body_str}\n}}\n"))
    }

    pub fn emit_block(&mut self, body: &[TypedStmt]) -> Result<String, CodegenError> {
        self.scopes.push(HashMap::new());

        let mut lines = Vec::new();
        let string_vars: Vec<String> = Vec::new();

        self.scope_defers.push(Vec::new());

        for s in body {
            if let TypedStmtKind::Let { ty, .. } | TypedStmtKind::Var { ty, .. } = &s.kind {
                if matches!(ty, Ty::String) {
                    // string_vars.push(name.clone());
                }
            } else if let TypedStmtKind::Defer { callee, .. } = &s.kind {
                let c_callee = self.emit_statement(callee)?;
                self.scope_defers.last_mut().unwrap().push(c_callee);
            } else if let TypedStmtKind::Return { .. } = &s.kind {
                for deferred_stmts in self.scope_defers.iter().rev() {
                    for stmt in deferred_stmts.iter().rev() {
                        lines.push(format!("    {}", stmt));
                    }
                }
            }

            let stmt = self.emit_statement(s)?;
            for line in stmt.lines() {
                lines.push(format!("    {line}"));
            }
        }

        let defers = self.scope_defers.pop().unwrap();
        for stmt in defers.iter().rev() {
            lines.push(format!("    {}", stmt));
        }

        for name in string_vars.iter().rev() {
            lines.push(format!("    vio_str_release({});", name));
        }

        self.scopes.pop();

        Ok(lines.join("\n"))
    }

    fn emit_assigning_block(
        &mut self,
        stmts: &[TypedStmt],
        res_var: &str,
    ) -> Result<String, CodegenError> {
        let mut stmts_c = Vec::new();
        if let Some((last, init)) = stmts.split_last() {
            for s in init {
                stmts_c.push(self.emit_statement(s)?);
            }

            if let TypedStmtKind::Expression(expr) = &last.kind {
                stmts_c.push(format!("{} = {};", res_var, self.emit_expression(expr)?));
            } else {
                stmts_c.push(self.emit_statement(last)?);
            }

            Ok(stmts_c.join("\n"))
        } else {
            Err(CodegenError::Unsupported("empty block".to_string()))
        }
    }

    fn format_params(&mut self, params: &[FuncParam]) -> String {
        let mut p_strs = Vec::new();
        for p in params {
            let ty = self.type_param_to_ty(p);

            let c_ty = self.c_type(&ty);

            p_strs.push(format!("{} {}", c_ty, p.name.replace("$", "_arg_")));
        }
        if p_strs.is_empty() {
            "void".to_string()
        } else {
            p_strs.join(", ")
        }
    }

    fn type_param_to_ty(&self, f: &FuncParam) -> Ty {
        let ty = match f.param_type.clone() {
            Type::Named(path) => {
                let name = path.segments.last().unwrap();
                match name.as_str() {
                    "Int" => Ty::Sized { signed: true },
                    "Int8" => Ty::Int {
                        bits: 8,
                        signed: true,
                    },
                    "Int16" => Ty::Int {
                        bits: 16,
                        signed: true,
                    },
                    "Int32" => Ty::Int {
                        bits: 32,
                        signed: true,
                    },
                    "Int64" => Ty::Int {
                        bits: 64,
                        signed: true,
                    },
                    "Int128" => Ty::Int {
                        bits: 128,
                        signed: true,
                    },

                    "UInt" => Ty::Sized { signed: false },
                    "UInt8" => Ty::Int {
                        bits: 8,
                        signed: false,
                    },
                    "UInt16" => Ty::Int {
                        bits: 16,
                        signed: false,
                    },
                    "UInt32" => Ty::Int {
                        bits: 32,
                        signed: false,
                    },
                    "UInt64" => Ty::Int {
                        bits: 64,
                        signed: false,
                    },
                    "UInt128" => Ty::Int {
                        bits: 128,
                        signed: false,
                    },

                    "Float32" => Ty::Float { bits: 32 },
                    "Float64" => Ty::Float { bits: 64 },
                    "String" => Ty::String,
                    "Bool" => Ty::Bool,
                    "Char" => Ty::Char,
                    _ => {
                        if self.type_subst.contains_key(name) {
                            Ty::Param(name.clone())
                        } else {
                            Ty::Struct(name.clone())
                        }
                    }
                }
            }
            Type::Array(inner) => {
                let param_ty_wrapper = &FuncParam {
                    name: "".to_string(),
                    annotated_name: "".to_string(),
                    param_type: *inner.clone(),
                    span: Span::default(),
                    kind: BindingKind::Param,
                    is_ref: false,
                };

                Ty::Array(Box::new(self.type_param_to_ty(param_ty_wrapper)))
            }
            Type::Fn { params, ret } => Ty::Fn {
                params: params
                    .iter()
                    .map(|p| {
                        let param_ty_wrapper = &FuncParam {
                            name: "".to_string(),
                            annotated_name: "".to_string(),
                            param_type: p.clone(),
                            span: Span::default(),
                            kind: BindingKind::Param,
                            is_ref: false,
                        };

                        self.type_param_to_ty(param_ty_wrapper)
                    })
                    .collect(),
                ret: Box::new(ret.as_ref().map_or(Ty::Unit, |r| {
                    let param_ty_wrapper = &FuncParam {
                        name: "".to_string(),
                        annotated_name: "".to_string(),
                        param_type: *r.clone(),
                        span: Span::default(),
                        kind: BindingKind::Param,
                        is_ref: false,
                    };

                    self.type_param_to_ty(param_ty_wrapper)
                })),
            },
            Type::SelfTy => self.current_self_type.clone().unwrap_or(Ty::Unit),
            _ => Ty::Unit,
        };

        if f.is_ref {
            Ty::Ref {
                inner: Box::new(ty),
                is_mut: matches!(f.kind, BindingKind::Var),
            }
        } else {
            ty
        }
    }

    fn correlate_operator(&mut self, op: &Token) -> Result<String, CodegenError> {
        Ok(String::from(match *op {
            Token::Assign => "=",
            Token::Equals => "==",
            Token::NotEquals => "!=",
            Token::Less => "<",
            Token::Greater => ">",
            Token::LessOrEquals => "<=",
            Token::GreaterOrEquals => ">=",

            Token::Add => "+",
            Token::Subtract => "-",
            Token::Multiply => "*",
            Token::Divide => "/",
            Token::Modulus => "%",
            Token::Increment => "++",
            Token::Decrement => "--",

            Token::AddAndAssign => "+=",
            Token::SubAndAssign => "-=",
            Token::MulAndAssign => "*=",
            Token::DivAndAssign => "/=",
            Token::ModAndAssign => "%=",

            Token::LogicAnd => "&&",
            Token::LogicOr => "||",
            Token::LogicNot => "!",

            Token::BitAnd => "&",
            Token::BitOr => "|",
            Token::BitXOR => "^",
            Token::BitNot => "~",

            _ => return Err(Unexpected("Not an operator".to_string())),
        }))
    }

    fn type_to_prefix<'a>(&self, ty: &'a Ty) -> Cow<'a, str> {
        match ty {
            Ty::Sized { signed: true } => Cow::from("int"),
            Ty::Sized { signed: false } => Cow::from("uint"),
            Ty::Int { signed: true, bits } => Cow::from(format!("int{bits}")),
            Ty::Int {
                signed: false,
                bits,
            } => Cow::from(format!("uint{bits}")),
            Ty::Float { bits } => Cow::from(format!("float{bits}")),
            Ty::String => Cow::from("string"),
            Ty::Char => Cow::from("char"),
            Ty::Bool => Cow::from("bool"),
            Ty::Struct(name) => Cow::from(name),
            Ty::Array(inner) => format!("Array_{}", self.type_to_prefix(inner)).into(),
            Ty::Ref { inner, .. } => self.type_to_prefix(inner),
            _ => Cow::from("unknown"),
        }
    }

    fn resolve_var_name(&self, name: &str) -> String {
        for scope in self.scopes.iter().rev() {
            if let Some(c_name) = scope.get(name) {
                return c_name.clone();
            }
        }

        name.replace("$", "_arg_")
    }

    fn does_block_return(body: &[TypedStmt]) -> bool {
        for s in body {
            match &s.kind {
                TypedStmtKind::Return { .. } => return true,
                TypedStmtKind::Expression(expr) => {
                    if let TypedExprKind::If {
                        then_block,
                        else_if,
                        else_block,
                        ..
                    } = &expr.kind
                    {
                        let does_return_if = Self::does_block_return(then_block);
                        let do_return_elifs = else_if
                            .iter()
                            .all(|elif| Self::does_block_return(&elif.block));
                        let does_return_else = Self::does_block_return(else_block);

                        if does_return_if
                            && do_return_elifs
                            && does_return_else
                            && !else_block.is_empty()
                        {
                            return true;
                        }
                    }
                }
                _ => {}
            }
        }
        false
    }
}
