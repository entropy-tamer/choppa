use shell_pool::{chain::ChainCommand, config::Config, dag::{Dag, DagNode, NodeId}, pool::ProcessPool};
use std::time::Duration;

#[tokio::test]
async fn test_dag_basic() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let mut dag = Dag::new();
    let node1 = DagNode::new(
        NodeId::new("node1".to_string()),
        ChainCommand::new("echo".to_string(), vec!["hello".to_string()]),
        vec![],
    );
    let node2 = DagNode::new(
        NodeId::new("node2".to_string()),
        ChainCommand::new("echo".to_string(), vec!["world".to_string()]),
        vec![],
    );
    dag.add_node(node1);
    dag.add_node(node2);
    
    let results = pool.execute_dag(dag).await.expect("dag should not fail");
    
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].exit_code, 0);
    assert_eq!(results[1].exit_code, 0);
    
    pool.shutdown();
}

#[tokio::test]
async fn test_dag_with_dependencies() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let mut dag = Dag::new();
    let node1 = DagNode::new(
        NodeId::new("node1".to_string()),
        ChainCommand::new("echo".to_string(), vec!["first".to_string()]),
        vec![],
    );
    let node2 = DagNode::new(
        NodeId::new("node2".to_string()),
        ChainCommand::new("echo".to_string(), vec!["second".to_string()]),
        vec![NodeId::new("node1".to_string())],
    );
    dag.add_node(node1);
    dag.add_node(node2);
    
    let results = pool.execute_dag(dag).await.expect("dag with dependencies should not fail");
    
    assert_eq!(results.len(), 2);
    
    pool.shutdown();
}

#[tokio::test]
async fn test_dag_with_timeout() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let mut dag = Dag::new();
    let node1 = DagNode::new(
        NodeId::new("node1".to_string()),
        ChainCommand::new("echo".to_string(), vec!["test".to_string()]),
        vec![],
    );
    dag.add_node(node1);
    
    let results = pool.execute_dag_with_timeout(dag, Duration::from_secs(5))
        .await
        .expect("dag with timeout should not fail");
    
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].exit_code, 0);
    
    pool.shutdown();
}

#[tokio::test]
async fn test_dag_empty() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let dag = Dag::new();
    
    let results = pool.execute_dag(dag).await.expect("empty dag should not fail");
    
    assert_eq!(results.len(), 0);
    
    pool.shutdown();
}

#[tokio::test]
async fn test_dag_cycle_detection() {
    let config = Config::default();
    let pool = ProcessPool::from_config(&config);
    
    let mut dag = Dag::new();
    let node1 = DagNode::new(
        NodeId::new("node1".to_string()),
        ChainCommand::new("echo".to_string(), vec!["a".to_string()]),
        vec![NodeId::new("node2".to_string())],
    );
    let node2 = DagNode::new(
        NodeId::new("node2".to_string()),
        ChainCommand::new("echo".to_string(), vec!["b".to_string()]),
        vec![NodeId::new("node1".to_string())],
    );
    dag.add_node(node1);
    dag.add_node(node2);
    
    let result = pool.execute_dag(dag).await;
    
    assert!(result.is_err());
    
    pool.shutdown();
}
