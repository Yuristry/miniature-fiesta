use actix_web::{get, post, web, App, HttpResponse, HttpServer, Responder};
use jieba_rs::Jieba;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use utoipa::{OpenApi, ToSchema};
use utoipa_swagger_ui::SwaggerUi;

// 文档结构体
#[derive(Debug, Serialize, Deserialize, ToSchema)]
struct Document {
    id: usize,
    content: String,
}

// 添加文档请求结构体
#[derive(Debug, Deserialize, ToSchema)]
struct AddDocumentRequest {
    content: String,
}

// 搜索请求结构体
#[derive(Debug, Deserialize, ToSchema)]
struct SearchRequest {
    query: String,
}

// 搜索结果结构体
#[derive(Debug, Serialize, ToSchema)]
struct SearchResult {
    id: usize,
    content: String,
    score: f64,
}

// 搜索引擎结构体
struct SearchEngine {
    jieba: Jieba,
    documents: Mutex<Vec<Document>>,
    index: Mutex<HashMap<String, HashSet<usize>>>,
    next_id: Mutex<usize>,
}

impl SearchEngine {
    // 创建新的搜索引擎实例
    fn new() -> Self {
        SearchEngine {
            jieba: Jieba::new(),
            documents: Mutex::new(Vec::new()),
            index: Mutex::new(HashMap::new()),
            next_id: Mutex::new(0),
        }
    }

    // 添加文档
    fn add_document(&self, content: String) -> usize {
        let mut documents = self.documents.lock().unwrap();
        let mut index = self.index.lock().unwrap();
        let mut next_id = self.next_id.lock().unwrap();

        let id = *next_id;
        *next_id += 1;

        // 创建文档
        let doc = Document { id, content: content.clone() };
        documents.push(doc);

        // 分词并建立索引
        let words = self.jieba.cut(&content, true);
        println!("文档ID {} 的分词结果: {:?}", id, words);
        for word in words {
            if !word.is_empty() && !word.chars().all(|c| c.is_whitespace() || c.is_ascii_punctuation()) {
                println!("添加索引: {} -> {}", word, id);
                index.entry(word.to_string())
                    .or_insert_with(HashSet::new)
                    .insert(id);
            }
        }

        id
    }

    // 搜索文档
    fn search(&self, query: String) -> Vec<SearchResult> {
        let documents = self.documents.lock().unwrap();
        let index = self.index.lock().unwrap();

        // 对查询进行分词
        let query_words = self.jieba.cut(&query, true);
        let query_words: Vec<_> = query_words
            .into_iter()
            .filter(|word| !word.is_empty() && !word.chars().all(|c| c.is_whitespace() || c.is_ascii_punctuation()))
            .collect();

        if query_words.is_empty() {
            return Vec::new();
        }

        // 计算每个文档的得分
        let mut scores: HashMap<usize, f64> = HashMap::new();
        
        for word in &query_words {
            if let Some(doc_ids) = index.get(*word) {
                for &doc_id in doc_ids {
                    *scores.entry(doc_id).or_insert(0.0) += 1.0;
                }
            }
        }

        // 将结果转换为SearchResult并排序
        let mut results: Vec<SearchResult> = scores
            .into_iter()
            .filter_map(|(id, score)| {
                documents.get(id).map(|doc| SearchResult {
                    id: doc.id,
                    content: doc.content.clone(),
                    score,
                })
            })
            .collect();

        // 按照分数降序排序
        results.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));

        results
    }
}

// 全局搜索引擎实例
lazy_static::lazy_static! {
    static ref SEARCH_ENGINE: SearchEngine = SearchEngine::new();
}

#[post("/api/documents")]
async fn add_document_handler(req: web::Json<AddDocumentRequest>) -> impl Responder {
    let id = SEARCH_ENGINE.add_document(req.content.clone());
    HttpResponse::Ok().json(serde_json::json!({"id": id}))
}

#[get("/api/documents/{id}")]
async fn get_document(id: web::Path<usize>) -> impl Responder {
    let documents = SEARCH_ENGINE.documents.lock().unwrap();
    if let Some(doc) = documents.iter().find(|d| d.id == *id) {
        HttpResponse::Ok().json(doc)
    } else {
        HttpResponse::NotFound().body("Document not found")
    }
}

#[get("/api/search")]
async fn search(req: web::Query<SearchRequest>) -> impl Responder {
    let results = SEARCH_ENGINE.search(req.query.clone());
    HttpResponse::Ok().json(results)
}

#[derive(OpenApi)]
#[openapi(info(title = "Mini Search Engine API", version = "1.0"))]
struct ApiDoc;


#[actix_web::main]
async fn main() -> std::io::Result<()> {
    println!("Mini Search Engine starting...");
    println!("Server is running on http://localhost:8080");
    println!("API endpoints:");
    println!("  POST /api/documents - Add a new document");
    println!("  GET /api/search?query=关键词 - Search documents");
    
    HttpServer::new(|| {
        App::new()
            .service(add_document_handler)
            .service(get_document)
            .service(search)
            .service(
                SwaggerUi::new("/swagger-ui/{_:.*}")
                    .url("/api-doc/openapi.json", ApiDoc::openapi()),
            )
    })
    .bind(("127.0.0.1", 8080))?
    .run()
    .await
}

// 测试用例
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_jieba_cut() {
        let jieba = Jieba::new();
        let text = "我是中国人，我爱我的祖国。";
        let words = jieba.cut(text, true);
        println!("分词测试结果: {:?}", words);
        assert!(!words.is_empty());
        assert!(words.contains(&"中国"));
        assert!(words.contains(&"人"));
    }

    #[test]
    fn test_add_document() {
        let engine = SearchEngine::new();
        let content = "Rust是一种系统编程语言，注重安全性、并发和性能。";
        let id = engine.add_document(content.to_string());
        assert_eq!(id, 0);

        let content2 = "中文分词是搜索引擎的重要组成部分。";
        let id2 = engine.add_document(content2.to_string());
        assert_eq!(id2, 1);
    }

    #[test]
    fn test_search() {
        let engine = SearchEngine::new();
        
        // 添加测试文档
        engine.add_document("Rust是一种系统编程语言，注重安全性、并发和性能。".to_string());
        engine.add_document("中文分词是搜索引擎的重要组成部分。".to_string());
        engine.add_document("Rust的所有权系统可以防止内存安全问题。".to_string());
        engine.add_document("搜索引擎需要高效的索引和查询算法。".to_string());
        
        // 测试搜索
        let results = engine.search("Rust".to_string());
        assert_eq!(results.len(), 2);
        assert!(results[0].content.contains("Rust"));
        assert!(results[1].content.contains("Rust"));
        
        let results = engine.search("搜索引擎".to_string());
        assert_eq!(results.len(), 2);
        assert!(results[0].content.contains("搜索引擎"));
        assert!(results[1].content.contains("搜索引擎"));
        
        let results = engine.search("中文分词".to_string());
        assert_eq!(results.len(), 1);
        assert!(results[0].content.contains("中文分词"));
    }
}
