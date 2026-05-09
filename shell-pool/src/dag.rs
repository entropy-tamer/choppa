use crate::executor::{CommandExecutor, CommandResult, ExecutorError};
use crate::chain::ChainCommand;
use std::collections::HashMap;
use std::time::Duration;
/// Unique identifier for DAG nodes
/// 
/// Used to reference nodes in the DAG structure and track dependencies.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub struct NodeId(String);

impl NodeId {
    /// Creates a new NodeId from a string
    pub fn new(id: String) -> Self {
        Self(id)
    }
    
    /// Returns the NodeId as a string slice
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Represents a node in the DAG with command and dependencies
/// 
/// Each node has a unique ID, a command to execute, and a list of
/// dependencies (other nodes that must complete before this node runs).
#[derive(Debug, Clone)]
pub struct DagNode {
    /// Unique identifier for the node
    pub id: NodeId,
    /// Command to execute for this node
    pub command: ChainCommand,
    /// Dependencies for this node (other nodes that must complete first)
    pub dependencies: Vec<NodeId>,
}

impl DagNode {
    /// Creates a new DagNode with the given ID, command, and dependencies
    pub fn new(id: NodeId, command: ChainCommand, dependencies: Vec<NodeId>) -> Self {
        Self {
            id,
            command,
            dependencies,
        }
    }
}

/// Directed Acyclic Graph for command execution with dependencies
/// 
/// Stores nodes (commands) and edges (dependencies). Uses topological
/// sorting to determine execution order that respects all dependencies.
pub struct Dag {
    /// Map of nodes in the DAG, keyed by NodeId
    nodes: HashMap<NodeId, DagNode>,
    /// Map of edges in the DAG, keyed by NodeId
    edges: HashMap<NodeId, Vec<NodeId>>,
}

impl Dag {
    /// Creates a new, empty DAG
    pub fn new() -> Self {
        Self {
            nodes: HashMap::new(),
            edges: HashMap::new(),
        }
    }
    
    /// Returns a reference to the nodes in the DAG
    pub fn nodes(&self) -> &HashMap<NodeId, DagNode> {
        &self.nodes
    }
    
    /// Returns a reference to the edges in the DAG
    pub fn edges(&self) -> &HashMap<NodeId, Vec<NodeId>> {
        &self.edges
    }
    
    /// Add a node to the DAG
    /// 
    /// Updates the edges map to reflect the node's dependencies,
    /// then adds the node to the nodes map.
    pub fn add_node(&mut self, node: DagNode) -> &mut Self {
        let id = node.id.clone();
        for dep in &node.dependencies {
            self.edges.entry(dep.clone()).or_default().push(id.clone());
        }
        self.nodes.insert(id, node);
        self
    }
    
    /// Perform topological sort to determine execution order
    /// 
    /// Uses Kahn's algorithm to sort nodes such that all dependencies
    /// of a node appear before the node itself. Returns an error if a
    /// cycle is detected (which would make the graph not a DAG).
    pub fn topological_sort(&self) -> Result<Vec<NodeId>, ExecutorError> {
        let mut in_degree: HashMap<NodeId, usize> = HashMap::new();
        let mut queue: Vec<NodeId> = Vec::new();
        let mut result: Vec<NodeId> = Vec::new();
        
        for node_id in self.nodes.keys() {
            in_degree.insert(node_id.clone(), 0);
        }
        
        for deps in self.edges.values() {
            for dep in deps {
                *in_degree.get_mut(dep).unwrap_or(&mut 0) += 1;
            }
        }
        
        for (node_id, degree) in &in_degree {
            if *degree == 0 {
                queue.push(node_id.clone());
            }
        }
        
        while let Some(node_id) = queue.pop() {
            result.push(node_id.clone());
            
            if let Some(deps) = self.edges.get(&node_id) {
                for dep in deps {
                    let degree = in_degree.get_mut(dep).expect("operation should succeed");
                    *degree -= 1;
                    if *degree == 0 {
                        queue.push(dep.clone());
                    }
                }
            }
        }
        
        if result.len() != self.nodes.len() {
            return Err(ExecutorError::ExecutionFailed("Cycle detected in DAG".to_string()));
        }
        
        Ok(result)
    }
}

/// Executes DAGs respecting dependency order
/// 
/// Uses topological sort to determine execution order, then
/// executes each command in sequence following that order.
pub struct DagExecutor {
    /// Underlying executor for individual commands
    executor: CommandExecutor,
}

impl DagExecutor {
    /// Creates a new DagExecutor with the given underlying executor
    pub fn new(executor: CommandExecutor) -> Self {
        Self { executor }
    }
    
    /// Execute DAG in topological order
    /// 
    /// Performs topological sort, then executes each command in order.
    /// Returns a HashMap mapping node IDs to their execution results.
    pub async fn execute(&self, dag: &Dag) -> Result<HashMap<NodeId, CommandResult>, ExecutorError> {
        let order = dag.topological_sort()?;
        let mut results: HashMap<NodeId, CommandResult> = HashMap::new();
        
        for node_id in order {
            if let Some(node) = dag.nodes.get(&node_id) {
                let args: Vec<&str> = node.command.args.iter().map(|s| s.as_str()).collect();
                let result = self.executor.execute(&node.command.command, &args).await?;
                results.insert(node_id.clone(), result);
            }
        }
        
        Ok(results)
    }
    
    /// Execute DAG with timeout in topological order
    /// 
    /// Same as execute but applies a timeout to each individual command.
    pub async fn execute_with_timeout(
        &self,
        dag: &Dag,
        timeout: Duration,
    ) -> Result<HashMap<NodeId, CommandResult>, ExecutorError> {
        let order = dag.topological_sort()?;
        let mut results: HashMap<NodeId, CommandResult> = HashMap::new();
        
        for node_id in order {
            if let Some(node) = dag.nodes.get(&node_id) {
                let args: Vec<&str> = node.command.args.iter().map(|s| s.as_str()).collect();
                let result = self.executor.execute_with_timeout(&node.command.command, &args, timeout).await?;
                results.insert(node_id.clone(), result);
            }
        }
        
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    
    #[test]
    fn test_dag_creation() {
        let mut dag = Dag::new();
        let node1 = DagNode::new(
            NodeId::new("node1".to_string()),
            ChainCommand::new("echo".to_string(), vec!["hello".to_string()]),
            vec![],
        );
        dag.add_node(node1);
        assert_eq!(dag.nodes.len(), 1);
    }
    
    #[test]
    fn test_topological_sort() {
        let mut dag = Dag::new();
        let node1 = DagNode::new(
            NodeId::new("node1".to_string()),
            ChainCommand::new("echo".to_string(), vec!["1".to_string()]),
            vec![],
        );
        let node2 = DagNode::new(
            NodeId::new("node2".to_string()),
            ChainCommand::new("echo".to_string(), vec!["2".to_string()]),
            vec![NodeId::new("node1".to_string())],
        );
        dag.add_node(node1);
        dag.add_node(node2);
        
        let order = dag.topological_sort().expect("operation should succeed");
        assert_eq!(order.len(), 2);
        assert_eq!(order[0], NodeId::new("node1".to_string()));
        assert_eq!(order[1], NodeId::new("node2".to_string()));
    }
}
